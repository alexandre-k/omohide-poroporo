//! The album's own keys, which encrypt the files, and the owner's key, which locks them.
//!
//! The album's keys are in one small file, locked with the first key in DRIVE_ENCRYPTION_KEY. It
//! is kept twice: in the database, and in Drive for whoever has to open the photos without this
//! server:
//!
//! ```text
//! おもひでぽろぽろ/アプリ用データ/album-keys.age
//! ```
//!
//! To change the owner's key, the new one goes in front of the old one. The server then locks the
//! album's keys with the new one and deletes the file that the old one opens. New files also get
//! a new album key, so that nothing the old key ever opened reaches them. No photo is touched.

use std::{
    collections::HashSet,
    sync::{Arc, PoisonError, atomic::Ordering},
};

use bytes::Bytes;
use futures_util::{StreamExt, stream};
use serde_json::json;

use crate::{encryption::Keyring, error::AppError};

use super::{
    KeyChange,
    gdrive::GDriveStorage,
    gdrive_album::Folder,
    gdrive_backup::MARK,
    gdrive_convert::Copy,
    gdrive_encryption::{SEALED_MIME, storage_error},
};

const NAME: &str = "album-keys.age";
/// The mark that tells the file apart from everything else in the folder.
const KIND: &str = "album-keys";
/// Far more than it can have.
const MAX_BYTES: u64 = 1_000_000;

#[derive(sqlx::FromRow)]
pub(super) struct Locked {
    pub locked: Vec<u8>,
    locked_with: String,
    drive_id: String,
}

/// The file in Drive.
pub(super) struct KeyFile {
    id: String,
    /// None: none of the owner's keys opens it.
    pub keys: Option<Keyring>,
}

impl GDriveStorage {
    /// The keys of the files. New files get the first one.
    pub(super) fn keys(&self) -> Result<Arc<Keyring>, AppError> {
        self.album_keys
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| {
                AppError::Storage(
                    "the file is encrypted, and DRIVE_ENCRYPTION_KEY is not set".into(),
                )
            })
    }

    fn use_keys(&self, keys: Keyring) {
        let mut known = self
            .album_keys
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *known = Some(Arc::new(keys));
    }

    pub(super) fn owner_keys(&self) -> Result<&Keyring, AppError> {
        self.cfg
            .encryption_keys
            .as_deref()
            .ok_or_else(|| AppError::Storage("DRIVE_ENCRYPTION_KEY is not set".into()))
    }

    pub(super) async fn locked_keys(&self) -> Result<Option<Locked>, AppError> {
        Ok(
            sqlx::query_as("SELECT locked, locked_with, drive_id FROM drive_album_keys")
                .fetch_optional(&self.db)
                .await?,
        )
    }

    async fn key_files(&self, owner: &Keyring) -> Result<Vec<KeyFile>, AppError> {
        let folder = self.folder(&Folder::App, &mut Default::default()).await?;
        self.key_files_in(&folder, owner).await
    }

    pub(super) async fn key_files_in(
        &self,
        folder: &str,
        owner: &Keyring,
    ) -> Result<Vec<KeyFile>, AppError> {
        let mut files = Vec::new();
        for file in self.marked_files(folder, KIND).await? {
            let mut content = self.stored_bytes(&file.id, 0..MAX_BYTES).await?;
            let mut locked = Vec::new();
            while let Some(part) = content.next().await {
                let part = part.map_err(|e| AppError::Storage(format!("Drive download: {e}")))?;
                locked.extend_from_slice(&part);
            }
            files.push(KeyFile {
                id: file.id,
                keys: owner.unlock(&locked).ok(),
            });
        }
        Ok(files)
    }

    /// The keys that the files need, and how many files need each.
    pub(super) async fn keys_in_use(&self) -> Result<Vec<(String, i64)>, AppError> {
        let mut used: Vec<(String, i64)> = sqlx::query_as(
            "SELECT recipient, COUNT(*) FROM drive_encrypted_files GROUP BY recipient",
        )
        .fetch_all(&self.db)
        .await?;
        let settings = self.settings().await?;
        if settings.enabled
            && let Some(recipient) = settings.recipient
            && !used.iter().any(|(r, _)| *r == recipient)
        {
            used.push((recipient, 0));
        }
        Ok(used)
    }

    /// Refuses to start with a key that does not open the files, before anything is written with
    /// it or a photo fails to open.
    pub async fn check_keys(&self) -> anyhow::Result<()> {
        let used = self.keys_in_use().await?;
        let locked = self.locked_keys().await?;
        let name = |fallback: &str| match &locked {
            Some(l) => l.locked_with.clone(),
            None => fallback.to_string(),
        };
        let Some(owner) = self.cfg.encryption_keys.as_deref() else {
            let files: i64 = used.iter().map(|(_, files)| files).sum();
            match used.first() {
                Some((key, _)) => return Err(wrong_key("is not set", &name(key), files, "")),
                None => return Ok(()),
            }
        };
        let mut known = owner.clone();
        if let Some(Ok(keys)) = locked.as_ref().map(|l| owner.unlock(&l.locked)) {
            known = keys.and(owner);
        }
        let missing = |known: &Keyring| -> Vec<(String, i64)> {
            let missing = used.iter().filter(|(key, _)| !known.has(key));
            missing.cloned().collect()
        };
        let mut looked = "";
        if !missing(&known).is_empty() {
            // A database from before the last change of the key: Drive has the keys as they are
            // now, locked with today's.
            match self.key_files(owner).await {
                Ok(files) => {
                    for keys in files.into_iter().filter_map(|f| f.keys) {
                        known = keys.and(&known);
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "could not look for the album's keys in Drive");
                    looked = " Google Drive, which may hold what is needed, could not be asked.";
                }
            }
        }
        let missing = missing(&known);
        if let Some((key, _)) = missing.first() {
            let problem = format!("holds another key ({})", owner.current());
            let files = missing.iter().map(|(_, files)| files).sum();
            return Err(wrong_key(&problem, &name(key), files, looked));
        }
        self.use_keys(known);
        Ok(())
    }

    /// Makes sure that the album's keys are locked with the owner's current key, here and in
    /// Drive, and that nothing is left in Drive that an older one opens. Cheap when all is well.
    /// Does nothing before encryption is first used.
    pub(super) async fn keep_album_keys(&self) -> Result<(), AppError> {
        self.settle_keys(false).await
    }

    /// `make`: encryption is about to be used.
    pub(super) async fn settle_keys(&self, make: bool) -> Result<(), AppError> {
        let _one_at_a_time = self.keys_lock.lock().await;
        let Ok(owner) = self.owner_keys() else {
            return Ok(());
        };
        let row = self.locked_keys().await?;
        let used = self.keys_in_use().await?;
        let was_used = !used.is_empty() || self.settings().await?.recipient.is_some();
        if !make && !was_used && row.is_none() {
            self.keys_settled.store(true, Ordering::Relaxed);
            return Ok(());
        }

        let files = self.key_files(owner).await?;
        let here = row.as_ref().and_then(|r| owner.unlock(&r.locked).ok());
        let mut found = here.clone();
        for keys in files.iter().filter_map(|f| f.keys.as_ref()) {
            found = Some(match found {
                Some(found) => found.and(keys),
                None => keys.clone(),
            });
        }
        let same_owner = row
            .as_ref()
            .is_none_or(|r| r.locked_with == owner.current());
        let mut keys = match found {
            Some(keys) if same_owner => keys,
            Some(keys) => owner.new_like().map_err(key_error)?.and(&keys),
            // Files from before the album had keys of its own are locked with the owner's.
            None if was_used => owner.new_like().map_err(key_error)?.and(owner),
            None => owner.new_like().map_err(key_error)?,
        };
        let used: HashSet<_> = used.into_iter().map(|(key, _)| key).collect();
        // What this server opened files with so far must never get lost, whatever happened to the
        // file in Drive since the start.
        if let Ok(known) = self.keys()
            && let Some(needed) = known.only(|key| !owner.has(key) || used.contains(key))
        {
            keys = keys.and(&needed);
        }

        // A file in Drive counts only when the current key alone opens it and it is complete.
        let current = owner
            .only(|key| key == owner.current())
            .expect("it has a first key");
        let right = |keys_there: &Keyring| keys_there.has_all(&keys);
        let in_place = match &row {
            Some(row) => {
                same_owner
                    && here.as_ref().is_some_and(right)
                    && files
                        .iter()
                        .any(|f| f.id == row.drive_id && f.keys.as_ref().is_some_and(right))
            }
            None => false,
        };
        let mut drive_id = row.map(|r| r.drive_id).unwrap_or_default();
        if !in_place {
            let locked = current.lock(&keys).map_err(key_error)?;
            drive_id = self.store_key_file(&locked).await?;
            sqlx::query(
                "INSERT INTO drive_album_keys (id, locked, locked_with, drive_id)
                 VALUES (1, ?, ?, ?)
                 ON CONFLICT(id) DO UPDATE SET locked = excluded.locked,
                     locked_with = excluded.locked_with, drive_id = excluded.drive_id",
            )
            .bind(&locked)
            .bind(owner.current())
            .bind(&drive_id)
            .execute(&self.db)
            .await?;
            tracing::info!(
                key = owner.current(),
                "the album's keys are locked with this key"
            );
        }
        // Only now, when they are kept in both places, a file may be encrypted with them.
        sqlx::query("UPDATE drive_encryption SET recipient = ? WHERE recipient IS NOT ?1")
            .bind(keys.current())
            .execute(&self.db)
            .await?;
        self.use_keys(keys.and(owner));

        // Not to the trash: the point of a new key is that the old one opens nothing any more.
        for file in files.iter().filter(|f| f.id != drive_id) {
            match &file.keys {
                Some(there) if keys.has_all(there) => self.delete_file(&file.id).await?,
                _ => tracing::warn!(
                    drive_id = file.id,
                    "a file with album keys in Drive opens with none of the owner's keys"
                ),
            }
        }
        self.keys_settled.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Returns once what is in Drive was read back and found equal.
    async fn store_key_file(&self, locked: &[u8]) -> Result<String, AppError> {
        let folder = self.folder(&Folder::App, &mut Default::default()).await?;
        let copy = Copy {
            metadata: json!({
                "name": NAME, "parents": [folder], "appProperties": { MARK: KIND },
            }),
            mime_type: SEALED_MIME,
            seal: None,
            size: locked.len() as u64,
        };
        let content = stream::iter([Ok(Bytes::copy_from_slice(locked))]);
        self.store_checked(copy, content).await
    }

    /// Where a change of the owner's key stands.
    pub(super) async fn key_change(&self) -> Result<Option<KeyChange>, AppError> {
        let owner = self.owner_keys()?;
        Ok(match self.locked_keys().await? {
            Some(row) if row.locked_with != owner.current() => Some(KeyChange::Running),
            Some(_) if owner.len() > 1 && self.keys_settled.load(Ordering::Relaxed) => {
                Some(KeyChange::Done)
            }
            _ => None,
        })
    }
}

fn key_error(e: anyhow::Error) -> AppError {
    storage_error("lock the album's keys")(e)
}

fn wrong_key(problem: &str, key: &str, files: i64, more: &str) -> anyhow::Error {
    let text = format!(
        "DRIVE_ENCRYPTION_KEY {problem}, but the album uses the key {key}, and {files} files in \
         Google Drive open only with it. Put that key back from your copy. To change to a new \
         key, put the new one in front of the old one. Nothing was changed.{more} See \
         \"Encryption\" in the README."
    );
    anyhow::anyhow!(text)
}
