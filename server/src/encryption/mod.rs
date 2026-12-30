//! Files that only the album's key opens, in the format of the `age` tool
//! (<https://age-encryption.org/v1>). `age` opens every one of them without this server, its code
//! or its database.
//!
//! There are two layers of keys. The album's own keys encrypt the files and never leave the
//! server unlocked. They are locked with the owner's key (DRIVE_ENCRYPTION_KEY), in one small
//! file, so the owner's key can change at any time without touching a photo.
//!
//! An age file is a header, which holds the file's own random key locked with the album's key,
//! and then the content in pieces of 64 KiB (`pieces`). The header is made and opened by the
//! `age` library. The pieces are done here, because a video is played from the middle and a
//! phone encrypts what it uploads (src/upload/encrypt.ts): it gets the key for that one file,
//! never the album's.

pub mod pieces;

use std::{
    cell::RefCell,
    collections::HashSet,
    fmt,
    io::{Read, Write},
    sync::Arc,
};

use age::secrecy::{ExposeSecret, SecretString};
use age_core::format::{FileKey, Stanza};
use anyhow::{Context, Result, anyhow, bail};
use futures_util::AsyncRead;
use hkdf::Hkdf;
use sha2::Sha256;

/// A classic public key is this long. A post-quantum one goes on for 1,900 characters.
const PUBLIC_CHARS: usize = 62;

/// At the end of the header, in front of the first piece.
const NONCE_BYTES: usize = 16;

/// Opens and makes the pieces of one file.
#[derive(Clone)]
pub struct PayloadKey(pub [u8; 32]);

/// A header and what goes with it.
#[derive(Clone)]
pub struct Seal {
    pub header: Vec<u8>,
    pub key: PayloadKey,
}

impl Seal {
    /// How long a file of `plain` bytes gets.
    pub fn stored_size(&self, plain: u64) -> u64 {
        self.header.len() as u64 + pieces::sealed_len(plain)
    }
}

struct Key {
    /// As `age-keygen` writes it.
    secret: SecretString,
    post_quantum: bool,
    identity: Box<dyn age::Identity + Send + Sync>,
    recipient: Box<dyn age::Recipient + Send + Sync>,
    /// How its public part begins, like `age1...`. No secret, and enough to tell keys apart.
    public: String,
}

/// Why a file did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// None of the keys is the right one.
    OtherKey,
    /// Changed, cut short, or no encrypted file at all.
    Damaged,
}

/// A key that locks, the first one, and older ones that still open what was made with them.
#[derive(Clone)]
pub struct Keyring(Vec<Arc<Key>>);

impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|k| &k.public))
            .finish()
    }
}

impl Keyring {
    /// Reads what `age-keygen` writes: one key per line, `#` starts a comment. Several keys may
    /// also stand in one line, which is easier to edit in a YAML file.
    pub fn parse(text: &str) -> Result<Self> {
        let mut keys = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            for word in line.split_whitespace() {
                // The line itself must not get into the log.
                let key = parse_key(word).ok_or_else(|| {
                    anyhow!(
                        "line {} is not a key made by age-keygen (AGE-SECRET-KEY-1...), or a \
                         part of it is missing",
                        i + 1
                    )
                })?;
                keys.push(Arc::new(key));
            }
        }
        if keys.is_empty() {
            bail!("it holds no key (AGE-SECRET-KEY-1...)");
        }
        Ok(Self(keys))
    }

    /// The public part of the key that locks: the first one.
    pub fn current(&self) -> &str {
        &self.0[0].public
    }

    pub fn has(&self, public: &str) -> bool {
        self.0.iter().any(|k| k.public == public)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn has_all(&self, other: &Keyring) -> bool {
        other.0.iter().all(|k| self.has(&k.public))
    }

    /// The same with the keys of another one behind it, each key once.
    pub fn and(&self, other: &Keyring) -> Keyring {
        let mut keys = self.0.clone();
        for key in &other.0 {
            if !keys.iter().any(|k| k.public == key.public) {
                keys.push(key.clone());
            }
        }
        Keyring(keys)
    }

    /// Only those of the keys that `keep` is true for. None: there is none.
    pub fn only(&self, keep: impl Fn(&str) -> bool) -> Option<Keyring> {
        let keys: Vec<_> = self.0.iter().filter(|k| keep(&k.public)).cloned().collect();
        (!keys.is_empty()).then_some(Keyring(keys))
    }

    /// A key that nobody has seen, of the same kind as the first one here.
    #[allow(deprecated)]
    pub fn new_like(&self) -> Result<Keyring> {
        let secret = match self.0[0].post_quantum {
            true => age::pq::Identity::generate().to_string(),
            false => age::x25519::Identity::generate().to_string(),
        };
        Keyring::parse(secret.expose_secret())
    }

    /// Another ring of keys as an age file that only the first key here opens. What is in it is
    /// a key file for the `age` tool.
    pub fn lock(&self, keys: &Keyring) -> Result<Vec<u8>> {
        let mut text = String::from(
            "# The keys of the album's files, for: age -d -i <this file> <photo>.age\n",
        );
        for key in &keys.0 {
            text.push_str(key.secret.expose_secret());
            text.push('\n');
        }
        let mut locked = Vec::new();
        let recipient = &*self.0[0].recipient as &dyn age::Recipient;
        let mut writer = age::Encryptor::with_recipients(std::iter::once(recipient))?
            .wrap_output(&mut locked)?;
        writer.write_all(text.as_bytes())?;
        writer.finish()?;
        Ok(locked)
    }

    /// What `lock` made, with any of the keys here.
    pub fn unlock(&self, locked: &[u8]) -> Result<Keyring> {
        let mut text = String::new();
        age::Decryptor::new(locked)?
            .decrypt(self.0.iter().map(|k| &*k.identity as &dyn age::Identity))?
            .read_to_string(&mut text)?;
        Keyring::parse(&text)
    }

    /// A new file with a key of its own, which only `current` opens.
    pub fn seal(&self) -> Result<Seal> {
        let watched = Watched::new(&*self.0[0].recipient);
        let mut header = Vec::new();
        age::Encryptor::with_recipients(std::iter::once(&watched as &dyn age::Recipient))?
            .wrap_output(&mut header)?;
        let key = payload_key(watched.file_key()?, &header)?;
        Ok(Seal { header, key })
    }

    /// Reads a whole encrypted file the way the `age` tool does: with these keys and nothing the
    /// album knows about the file, and with none of the code in `pieces`. `see` gets the content
    /// as it opens, which counts for something only when the end was reached.
    pub async fn read_as_age_does<R: AsyncRead + Unpin>(
        &self,
        file: R,
        mut see: impl FnMut(&[u8]),
    ) -> Result<(), Unreadable> {
        let damaged = |_| Unreadable::Damaged;
        let mut content = age::Decryptor::new_async(file)
            .await
            .map_err(|_| Unreadable::Damaged)?
            .decrypt_async(self.0.iter().map(|k| &*k.identity as &dyn age::Identity))
            .map_err(|e| match e {
                age::DecryptError::NoMatchingKeys => Unreadable::OtherKey,
                _ => Unreadable::Damaged,
            })?;
        let mut part = vec![0; pieces::PIECE];
        loop {
            let read = futures_util::AsyncReadExt::read(&mut content, &mut part);
            match read.await.map_err(damaged)? {
                0 => return Ok(()),
                read => see(&part[..read]),
            }
        }
    }

    /// The key of a file that starts with this header.
    pub fn open(&self, header: &[u8]) -> Result<Seal> {
        for key in &self.0 {
            let watched = Watched::new(&*key.identity);
            match age::Decryptor::new(header)
                .context("not an age header")?
                .decrypt(std::iter::once(&watched as &dyn age::Identity))
            {
                Ok(_) => {
                    return Ok(Seal {
                        header: header.to_vec(),
                        key: payload_key(watched.file_key()?, header)?,
                    });
                }
                Err(age::DecryptError::NoMatchingKeys) => {}
                Err(e) => return Err(e).context("damaged age header"),
            }
        }
        bail!("none of the keys opens it")
    }
}

/// Keys from before age had post-quantum ones are what most people have, so both kinds do.
#[allow(deprecated)]
fn parse_key(line: &str) -> Option<Key> {
    let public = |recipient: String| recipient.chars().take(PUBLIC_CHARS).collect();
    if let Ok(identity) = line.parse::<age::x25519::Identity>() {
        let recipient = identity.to_public();
        return Some(Key {
            secret: identity.to_string(),
            post_quantum: false,
            public: public(recipient.to_string()),
            identity: Box::new(identity),
            recipient: Box::new(recipient),
        });
    }
    let identity = line.parse::<age::pq::Identity>().ok()?;
    let recipient = identity.to_public();
    Some(Key {
        secret: identity.to_string(),
        post_quantum: true,
        public: public(recipient.to_string()),
        identity: Box::new(identity),
        recipient: Box::new(recipient),
    })
}

/// Notes down the file key on its way through the `age` library, which only hands out readers
/// and writers for whole files.
struct Watched<'a, T: ?Sized> {
    inner: &'a T,
    seen: RefCell<Option<[u8; 16]>>,
}

impl<'a, T: ?Sized> Watched<'a, T> {
    fn new(inner: &'a T) -> Self {
        Self {
            inner,
            seen: RefCell::default(),
        }
    }

    fn file_key(&self) -> Result<[u8; 16]> {
        self.seen.borrow().context("age used no key")
    }
}

impl<T: age::Recipient + ?Sized> age::Recipient for Watched<'_, T> {
    fn wrap_file_key(
        &self,
        file_key: &FileKey,
    ) -> Result<(Vec<Stanza>, HashSet<String>), age::EncryptError> {
        self.seen.replace(Some(*file_key.expose_secret()));
        self.inner.wrap_file_key(file_key)
    }
}

impl<T: age::Identity + ?Sized> age::Identity for Watched<'_, T> {
    fn unwrap_stanza(&self, stanza: &Stanza) -> Option<Result<FileKey, age::DecryptError>> {
        let opened = self.inner.unwrap_stanza(stanza);
        if let Some(Ok(file_key)) = &opened {
            self.seen.replace(Some(*file_key.expose_secret()));
        }
        opened
    }
}

/// As the format says: HKDF-SHA-256 of the file key, with the nonce as salt.
fn payload_key(file_key: [u8; 16], header: &[u8]) -> Result<PayloadKey> {
    let nonce = &header[header.len().saturating_sub(NONCE_BYTES)..];
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(Some(nonce), &file_key)
        .expand(b"payload", &mut key)
        .map_err(|e| anyhow!("derive the payload key: {e}"))?;
    Ok(PayloadKey(key))
}

#[cfg(test)]
pub mod tests;
