//! A second Google account that can only look: a service account whose key is on this server. Its
//! short-lived token may leave the server, unlike the album's own, which can change and delete
//! everything. The token opens every file that is shared with that account, so what is shared is
//! decided one file at a time (`gdrive_direct_reading`).

use std::fmt;

use anyhow::{Context, Result, bail};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use chrono::Utc;
use ring::{
    rand::SystemRandom,
    signature::{RSA_PKCS1_SHA256, RsaKeyPair},
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

use crate::{
    error::AppError,
    metrics::{SendTo, Service},
};

/// Reading, and nothing else.
pub const VIEWER_SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
/// The longest that Google allows.
const LIFETIME_SECS: i64 = 3600;
/// A device gets a token that is good for at least this long.
const RENEW_BEFORE_SECS: i64 = 600;

/// The key file that Google Cloud makes for a service account.
#[derive(Clone)]
pub struct ViewerKey {
    pub email: String,
    /// PKCS#8
    private_key: Vec<u8>,
}

/// The key must not get into a log.
impl fmt::Debug for ViewerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ViewerKey").field(&self.email).finish()
    }
}

impl ViewerKey {
    /// The whole JSON file, as it is or in Base64, which is easier to keep in one line.
    pub fn parse(text: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct File {
            client_email: String,
            private_key: String,
        }
        let text = text.trim();
        let decoded;
        let json = if text.starts_with('{') {
            text.as_bytes()
        } else {
            let packed: String = text.split_whitespace().collect();
            decoded = STANDARD.decode(packed).ok().unwrap_or_default();
            &decoded
        };
        // Serde's own words could repeat a part of the key.
        let Ok(file) = serde_json::from_slice::<File>(json) else {
            bail!("it is not the JSON key file of a Google service account");
        };
        let body: String = file
            .private_key
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .flat_map(str::split_whitespace)
            .collect();
        let private_key = STANDARD.decode(body).ok().unwrap_or_default();
        if RsaKeyPair::from_pkcs8(&private_key).is_err() {
            bail!("the private key in it is damaged");
        }
        Ok(Self {
            email: file.client_email,
            private_key,
        })
    }

    /// What Google exchanges for a token.
    fn assertion(&self, token_url: &str, now: i64) -> Result<String> {
        let encode = |value: serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let claims = json!({
            "iss": self.email, "scope": VIEWER_SCOPE, "aud": token_url,
            "iat": now, "exp": now + LIFETIME_SECS,
        });
        let text = format!(
            "{}.{}",
            encode(json!({ "alg": "RS256", "typ": "JWT" })),
            encode(claims)
        );
        let key = RsaKeyPair::from_pkcs8(&self.private_key)
            .ok()
            .context("the private key is damaged")?;
        let mut signature = vec![0; key.public().modulus_len()];
        key.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            text.as_bytes(),
            &mut signature,
        )
        .ok()
        .context("could not sign with the private key")?;
        Ok(format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

#[derive(Clone)]
pub struct ViewerToken {
    pub token: String,
    expires_at: i64,
}

impl ViewerToken {
    pub fn expires_in(&self) -> i64 {
        (self.expires_at - Utc::now().timestamp()).max(0)
    }
}

pub struct Viewer {
    pub key: ViewerKey,
    current: Mutex<Option<ViewerToken>>,
}

impl Viewer {
    pub fn new(key: ViewerKey) -> Self {
        Self {
            key,
            current: Mutex::default(),
        }
    }

    pub async fn token(
        &self,
        http: &reqwest::Client,
        token_url: &str,
    ) -> Result<ViewerToken, AppError> {
        #[derive(Deserialize)]
        struct Answer {
            access_token: String,
            expires_in: i64,
        }
        let mut current = self.current.lock().await;
        if let Some(token) = current
            .as_ref()
            .filter(|t| t.expires_in() > RENEW_BEFORE_SECS)
        {
            return Ok(token.clone());
        }
        let failed = |e: String| AppError::Storage(format!("the view-only Google account: {e}"));
        let now = Utc::now().timestamp();
        let assertion = self
            .key
            .assertion(token_url, now)
            .map_err(|e| failed(e.to_string()))?;
        let answer = http
            .post(token_url)
            .form(&[("grant_type", GRANT_TYPE), ("assertion", &assertion)])
            .timeout(super::gdrive::METADATA_TIMEOUT)
            .send_to(Service::Google)
            .await
            .map_err(|e| failed(e.to_string()))?;
        let status = answer.status();
        if !status.is_success() {
            let body = answer.text().await.unwrap_or_default();
            return Err(failed(format!("HTTP {status}: {body}")));
        }
        let answer: Answer = answer.json().await.map_err(|e| failed(e.to_string()))?;
        let token = ViewerToken {
            token: answer.access_token,
            expires_at: now + answer.expires_in,
        };
        *current = Some(token.clone());
        Ok(token)
    }
}

#[cfg(test)]
pub mod tests {
    use std::{process::Command, sync::OnceLock};

    use super::*;

    /// With a key made on the spot, because none belongs in a public repository.
    pub fn key_file() -> String {
        static KEY: OnceLock<String> = OnceLock::new();
        let private_key = KEY.get_or_init(|| {
            let made = Command::new("openssl")
                .args(["genpkey", "-algorithm", "RSA", "-pkeyopt"])
                .arg("rsa_keygen_bits:2048")
                .output()
                .expect("these tests need the openssl command");
            String::from_utf8(made.stdout).unwrap()
        });
        json!({
            "type": "service_account",
            "client_email": "viewer@album.test",
            "private_key": private_key,
        })
        .to_string()
    }

    #[test]
    fn the_key_file_is_read_as_it_is_or_in_base64() {
        let file = key_file();
        for text in [file.clone(), STANDARD.encode(&file)] {
            assert_eq!(ViewerKey::parse(&text).unwrap().email, "viewer@album.test");
        }
        for text in [
            "",
            "{}",
            "not a key",
            r#"{"client_email":"a","private_key":"b"}"#,
        ] {
            assert!(ViewerKey::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn the_key_never_shows() {
        let key = ViewerKey::parse(&key_file()).unwrap();
        assert_eq!(format!("{key:?}"), r#"ViewerKey("viewer@album.test")"#);
    }

    #[test]
    fn it_asks_for_reading_only_and_signs_that() {
        let key = ViewerKey::parse(&key_file()).unwrap();
        let assertion = key.assertion("https://token.test", 1000).unwrap();
        let (text, signature) = assertion.rsplit_once('.').unwrap();
        let claims = text.split_once('.').unwrap().1;
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
        assert_eq!(
            claims,
            json!({
                "iss": "viewer@album.test", "scope": VIEWER_SCOPE, "aud": "https://token.test",
                "iat": 1000, "exp": 4600,
            })
        );
        let pair = RsaKeyPair::from_pkcs8(&key.private_key).unwrap();
        ring::signature::UnparsedPublicKey::new(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            pair.public().as_ref(),
        )
        .verify(text.as_bytes(), &URL_SAFE_NO_PAD.decode(signature).unwrap())
        .unwrap();
    }
}
