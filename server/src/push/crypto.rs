//! What a push service asks for: messages only the phone can read (RFC 8291) and a signature
//! that shows they come from this server (VAPID, RFC 8292).

use anyhow::{Context, Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hkdf::Hkdf;
use p256::{
    PublicKey, SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::sec1::ToSec1Point,
};
use rand::RngCore;
use ring::aead;
use serde_json::json;
use sha2::Sha256;

/// The largest record, header included, that every push service takes.
const RECORD_SIZE: u32 = 4096;
const HEADER_LEN: usize = 16 + 4 + 1 + 65;

/// A signature is good for 6 to 12 hours; push services refuse more than 24.
const TOKEN_STEP_SECS: i64 = 6 * 3600;

/// The server's own key pair, which phones subscribe to.
pub struct ServerKey {
    signing: SigningKey,
    /// As the browser's `applicationServerKey` takes it.
    pub public: String,
}

impl ServerKey {
    /// Always the same pair for the same `SESSION_SECRET`. So there is nothing to set up or to
    /// store, the database copies in Drive hold no key, and phones stay subscribed after a
    /// restore. With a new secret, each phone subscribes again when the album is next opened.
    pub fn derive(session_secret: &str) -> Self {
        let hk = Hkdf::<Sha256>::new(None, session_secret.as_bytes());
        // A value outside the curve's range is next to impossible, but it would be permanent.
        let secret = (0u8..=255)
            .find_map(|attempt| {
                let mut bytes = [0u8; 32];
                hk.expand_multi_info(&[b"omohide web push key", &[attempt]], &mut bytes)
                    .expect("32 bytes is a valid length");
                SecretKey::from_slice(&bytes).ok()
            })
            .expect("one of 256 values is a valid key");
        Self {
            public: URL_SAFE_NO_PAD.encode(public_bytes(&secret.public_key())),
            signing: SigningKey::from(&secret),
        }
    }

    /// The `Authorization` header for a push service. `contact` is a web address of this album.
    /// The same within each 6 hours, because Apple wants no new one more than once an hour.
    pub fn authorization(&self, service_origin: &str, contact: &str, now: i64) -> String {
        let expires = (now / TOKEN_STEP_SECS + 2) * TOKEN_STEP_SECS;
        let header = URL_SAFE_NO_PAD.encode(r#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = json!({ "aud": service_origin, "exp": expires, "sub": contact });
        let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
        let signed = format!("{header}.{claims}");
        let signature: Signature = self.signing.sign(signed.as_bytes());
        let signature = URL_SAFE_NO_PAD.encode(signature.to_bytes());
        format!("vapid t={signed}.{signature}, k={}", self.public)
    }
}

/// The two values that a browser gives with a subscription.
pub struct PhoneKeys {
    public: PublicKey,
    auth: Vec<u8>,
}

impl PhoneKeys {
    pub fn parse(p256dh: &str, auth: &str) -> Result<Self> {
        let decode = |s: &str| URL_SAFE_NO_PAD.decode(s.trim_end_matches('='));
        let auth = decode(auth).context("auth")?;
        ensure!(auth.len() == 16, "auth has {} bytes, not 16", auth.len());
        Ok(Self {
            public: PublicKey::from_sec1_bytes(&decode(p256dh).context("p256dh")?)
                .map_err(|_| anyhow!("p256dh is not a point on the curve"))?,
            auth,
        })
    }

    /// The body of a push request, with `Content-Encoding: aes128gcm`.
    pub fn encrypt(&self, message: &[u8]) -> Result<Vec<u8>> {
        let mut salt = [0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let one_time = SecretKey::from_slice(&bytes).map_err(|_| anyhow!("unusable random key"))?;
        self.encrypt_with(message, &one_time, &salt)
    }

    fn encrypt_with(&self, message: &[u8], one_time: &SecretKey, salt: &[u8]) -> Result<Vec<u8>> {
        let ours = public_bytes(&one_time.public_key());
        let theirs = public_bytes(&self.public);
        let shared = one_time.diffie_hellman(&self.public);

        let mut input = [0u8; 32];
        Hkdf::<Sha256>::new(Some(&self.auth), shared.raw_secret_bytes())
            .expand_multi_info(&[b"WebPush: info\0", &theirs, &ours], &mut input)
            .expect("valid length");
        let hk = Hkdf::<Sha256>::new(Some(salt), &input);
        let mut key = [0u8; 16];
        hk.expand(b"Content-Encoding: aes128gcm\0", &mut key)
            .expect("valid length");
        let mut nonce = [0u8; 12];
        hk.expand(b"Content-Encoding: nonce\0", &mut nonce)
            .expect("valid length");

        let mut body = Vec::with_capacity(HEADER_LEN + message.len() + 1 + 16);
        body.extend_from_slice(salt);
        body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
        body.push(ours.len() as u8);
        body.extend_from_slice(&ours);

        let mut text = message.to_vec();
        // Marks the last record.
        text.push(2);
        let key = aead::UnboundKey::new(&aead::AES_128_GCM, &key).expect("16 bytes");
        aead::LessSafeKey::new(key)
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut text,
            )
            .map_err(|_| anyhow!("encryption failed"))?;
        body.extend_from_slice(&text);
        ensure!(body.len() <= RECORD_SIZE as usize, "message is too long");
        Ok(body)
    }
}

fn public_bytes(key: &PublicKey) -> Vec<u8> {
    key.to_sec1_point(false).as_bytes().to_vec()
}

/// The phone's side, for tests.
#[cfg(test)]
pub mod phone {
    use super::*;

    pub struct Phone(SecretKey, [u8; 16]);

    impl Phone {
        pub fn new(seed: u8) -> Self {
            Self(SecretKey::from_slice(&[seed; 32]).unwrap(), [seed; 16])
        }

        /// `p256dh` and `auth`
        pub fn keys(&self) -> (String, String) {
            (
                URL_SAFE_NO_PAD.encode(public_bytes(&self.0.public_key())),
                URL_SAFE_NO_PAD.encode(self.1),
            )
        }

        pub fn decrypt(&self, body: &[u8]) -> Vec<u8> {
            let (salt, sender) = (&body[..16], &body[21..HEADER_LEN]);
            let shared = self
                .0
                .diffie_hellman(&PublicKey::from_sec1_bytes(sender).unwrap());
            let own = public_bytes(&self.0.public_key());
            let (mut input, mut key, mut nonce) = ([0u8; 32], [0u8; 16], [0u8; 12]);
            Hkdf::<Sha256>::new(Some(&self.1), shared.raw_secret_bytes())
                .expand_multi_info(&[b"WebPush: info\0", &own, sender], &mut input)
                .unwrap();
            let hk = Hkdf::<Sha256>::new(Some(salt), &input);
            hk.expand(b"Content-Encoding: aes128gcm\0", &mut key)
                .unwrap();
            hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
            let key = aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap();
            let mut text = body[HEADER_LEN..].to_vec();
            let text = aead::LessSafeKey::new(key)
                .open_in_place(
                    aead::Nonce::assume_unique_for_key(nonce),
                    aead::Aad::empty(),
                    &mut text,
                )
                .unwrap();
            assert_eq!(text.last(), Some(&2));
            text[..text.len() - 1].to_vec()
        }
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{VerifyingKey, signature::Verifier};

    use super::*;

    /// The example of RFC 8291, section 5.
    #[test]
    fn encrypts_like_the_example_in_the_standard() {
        let keys = PhoneKeys::parse(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "BTBZMqHH6r4Tts7J_aSIgg",
        )
        .unwrap();
        let decode = |s: &str| URL_SAFE_NO_PAD.decode(s).unwrap();
        let one_time =
            SecretKey::from_slice(&decode("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")).unwrap();
        let body = keys
            .encrypt_with(
                b"When I grow up, I want to be a watermelon",
                &one_time,
                &decode("DGv6ra1nlYgDCS1FRnbzlw"),
            )
            .unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn every_message_is_encrypted_anew_and_a_long_one_refused() {
        let phone = phone::Phone::new(7);
        let (p256dh, auth) = phone.keys();
        let keys = PhoneKeys::parse(&p256dh, &auth).unwrap();
        let (a, b) = (keys.encrypt(b"hello"), keys.encrypt(b"hello"));
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_ne!(a, b);
        assert_eq!(phone.decrypt(&a), b"hello");
        assert!(keys.encrypt(&[b'x'; 4096]).is_err());
    }

    #[test]
    fn the_key_depends_only_on_the_secret() {
        let key = ServerKey::derive("a long random string");
        assert_eq!(key.public, ServerKey::derive("a long random string").public);
        assert_ne!(key.public, ServerKey::derive("another string").public);
        // An uncompressed point, as browsers want it.
        let bytes = URL_SAFE_NO_PAD.decode(&key.public).unwrap();
        assert_eq!((bytes.len(), bytes[0]), (65, 4));
    }

    #[test]
    fn the_signature_names_the_service_and_ends_within_a_day() {
        let key = ServerKey::derive("secret");
        let now = 1_798_500_000;
        let header = key.authorization("https://push.test", "https://album.test", now);
        let token = header.strip_prefix("vapid t=").unwrap();
        let (token, public) = token.split_once(", k=").unwrap();
        assert_eq!(public, key.public);

        let (signed, signature) = token.rsplit_once('.').unwrap();
        let point = URL_SAFE_NO_PAD.decode(public).unwrap();
        VerifyingKey::from_sec1_bytes(&point)
            .unwrap()
            .verify(
                signed.as_bytes(),
                &Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap(),
            )
            .unwrap();
        let claims = URL_SAFE_NO_PAD
            .decode(signed.split_once('.').unwrap().1)
            .unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
        assert_eq!(claims["aud"], "https://push.test");
        assert_eq!(claims["sub"], "https://album.test");
        let lasts = claims["exp"].as_i64().unwrap() - now;
        assert!((6 * 3600..=12 * 3600).contains(&lasts), "{lasts}");

        let soon_after = key.authorization("https://push.test", "https://album.test", now + 1);
        assert_eq!(header, soon_after);
    }
}
