//! Files that only the album's key opens, in the format of the `age` tool
//! (<https://age-encryption.org/v1>). `age -d -i key.txt photo.jpg.age` opens every one of them
//! without this server, its code or its database.
//!
//! An age file is a header, which holds the file's own random key locked with the album's key,
//! and then the content in pieces of 64 KiB (`pieces`). The header is made and opened by the
//! `age` library. The pieces are done here, because a video is played from the middle and a
//! phone encrypts what it uploads (src/upload/encrypt.ts): it gets the key for that one file,
//! never the album's.

pub mod pieces;

use std::{cell::RefCell, collections::HashSet, fmt};

use age::secrecy::ExposeSecret;
use age_core::format::{FileKey, Stanza};
use anyhow::{Context, Result, anyhow, bail};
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

struct AlbumKey {
    identity: Box<dyn age::Identity + Send + Sync>,
    recipient: Box<dyn age::Recipient + Send + Sync>,
    /// How its public part begins, like `age1...`. No secret, and enough to tell keys apart.
    public: String,
}

/// The key for new files, and older ones that still open files made with them.
pub struct Keyring(Vec<AlbumKey>);

impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|k| &k.public))
            .finish()
    }
}

impl Keyring {
    /// Reads what `age-keygen` writes: one key per line, `#` starts a comment.
    pub fn parse(text: &str) -> Result<Self> {
        let mut keys = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // The line itself must not get into the log.
            let key = parse_key(line).ok_or_else(|| {
                anyhow!(
                    "line {} is not a key made by age-keygen (AGE-SECRET-KEY-1...), or a part of \
                     it is missing",
                    i + 1
                )
            })?;
            keys.push(key);
        }
        if keys.is_empty() {
            bail!("it holds no key (AGE-SECRET-KEY-1...)");
        }
        Ok(Self(keys))
    }

    /// The public part of the key for new files: the first one.
    pub fn current(&self) -> &str {
        &self.0[0].public
    }

    pub fn has(&self, public: &str) -> bool {
        self.0.iter().any(|k| k.public == public)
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
fn parse_key(line: &str) -> Option<AlbumKey> {
    let public = |recipient: String| recipient.chars().take(PUBLIC_CHARS).collect();
    if let Ok(identity) = line.parse::<age::x25519::Identity>() {
        let recipient = identity.to_public();
        return Some(AlbumKey {
            public: public(recipient.to_string()),
            identity: Box::new(identity),
            recipient: Box::new(recipient),
        });
    }
    let identity = line.parse::<age::pq::Identity>().ok()?;
    let recipient = identity.to_public();
    Some(AlbumKey {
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
