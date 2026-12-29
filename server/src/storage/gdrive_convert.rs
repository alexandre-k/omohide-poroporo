//! Brings files from before in line with the encryption setting, one after the other, when an
//! owner asked for it.
//!
//! Drive cannot change a file in place without losing the old one, so each file is copied under a
//! new id, read back, opened and compared with the original. Only then the database points to the
//! copy, in one step, and the original goes to Drive's trash. It can stop anywhere: what was done
//! stays done, and a copy that was not finished is thrown away.

use std::{
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use bytes::Bytes;
use futures_util::{Stream, StreamExt, TryStreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    encryption::{Seal, pieces},
    error::AppError,
};

use super::{
    ConversionTrouble,
    gdrive::GDriveStorage,
    gdrive_album::Folder,
    gdrive_encryption::{SEALED_MIME, SEALED_SUFFIX},
};

/// Leaves most of the line to the family. 100 GB take three and a half hours.
const BYTES_PER_SECOND: u64 = 8_000_000;
/// New photos must always fit. The originals count until Drive's trash is emptied.
const KEEP_FREE: u64 = 5_000_000_000;
/// Drive is taken to be down after this many failures in a row, and the pass stops.
const MAX_FAILURES_IN_A_ROW: usize = 5;

/// A stream that knows the hash and the length of what went through it.
#[derive(Clone, Default)]
struct Passed(Arc<Mutex<(Sha256, u64)>>);

impl Passed {
    fn add(&self, bytes: &Bytes) {
        let mut passed = self.0.lock().expect("never poisoned");
        passed.0.update(bytes);
        passed.1 += bytes.len() as u64;
    }

    fn result(&self) -> (Vec<u8>, u64) {
        let passed = self.0.lock().expect("never poisoned");
        (passed.0.clone().finalize().to_vec(), passed.1)
    }
}

fn paced<S: Stream<Item = io::Result<Bytes>>>(body: S) -> impl Stream<Item = io::Result<Bytes>> {
    let start = Instant::now();
    let mut sent = 0;
    body.then(move |part| {
        sent += part.as_ref().map_or(0, |bytes| bytes.len() as u64);
        let due = Duration::from_millis(sent * 1000 / BYTES_PER_SECOND);
        async move {
            tokio::time::sleep(due.saturating_sub(start.elapsed())).await;
            part
        }
    })
}

/// A file about to be stored, encrypted when it has a seal.
pub(super) struct Copy<'a> {
    pub metadata: Value,
    pub mime_type: &'a str,
    pub seal: Option<&'a Seal>,
    pub size: u64,
}

enum Failure {
    Stopped,
    NoSpace,
    Other(AppError),
}

impl<E: Into<AppError>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Other(e.into())
    }
}

/// What is wrong with a file, as SQL over its Drive id. `?1`: encrypt; `?2`: the key for it.
const NOT_IN_LINE: &str = "CASE WHEN ?1
     THEN NOT EXISTS (SELECT 1 FROM drive_encrypted_files e WHERE e.drive_id = id AND e.recipient = ?2)
     ELSE EXISTS (SELECT 1 FROM drive_encrypted_files e WHERE e.drive_id = id) END";

/// A key with a slash was reserved but never uploaded.
const FILES: &str = "SELECT m.id AS moment_id, m.created_at, m.object_key AS id FROM moments m
     WHERE m.storage_backend = 'gdrive' AND m.object_key NOT LIKE '%/%'
     UNION ALL
     SELECT m.id, m.created_at, m.thumb_object_key FROM moments m
     WHERE m.storage_backend = 'gdrive' AND m.thumb_object_key NOT LIKE '%/%'";

impl GDriveStorage {
    /// How many photos and videos are not as the setting wants them.
    pub(super) async fn moments_to_convert(&self, encrypt: bool) -> Result<i64, AppError> {
        Ok(sqlx::query_scalar(&format!(
            "SELECT COUNT(DISTINCT moment_id) FROM ({FILES}) WHERE {NOT_IN_LINE}"
        ))
        .bind(encrypt)
        .bind(self.keys()?.current())
        .fetch_one(&self.db)
        .await?)
    }

    async fn files_to_convert(&self, encrypt: bool) -> Result<Vec<String>, AppError> {
        let ids: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT id FROM ({FILES}) WHERE {NOT_IN_LINE} ORDER BY created_at, moment_id"
        ))
        .bind(encrypt)
        .bind(self.keys()?.current())
        .fetch_all(&self.db)
        .await?;
        let gone = self.left_alone.lock().await;
        Ok(ids.into_iter().filter(|id| !gone.contains(id)).collect())
    }

    /// One pass over everything that is not in line. Does nothing unless an owner asked for it.
    pub(super) async fn convert_files(&self) -> Result<(), AppError> {
        let _one_at_a_time = self.conversion_lock.lock().await;
        let settings = self.settings().await?;
        if !settings.converting {
            return Ok(());
        }
        let encrypt = settings.enabled;
        let (trouble, outcome) = match self.convert_pass(encrypt).await {
            Ok(()) | Err(Failure::Stopped) => (None, Ok(())),
            Err(Failure::NoSpace) => {
                tracing::warn!("converting waits: Google Drive has too little space left");
                (Some(ConversionTrouble::Space), Ok(()))
            }
            Err(Failure::Other(e)) => (Some(ConversionTrouble::Drive), Err(e)),
        };
        *self.conversion_trouble.lock().await = trouble;
        // Takes the originals out of the folders, also after a pass that stopped halfway.
        let synced = self.sync().await;
        outcome.and(synced)
    }

    async fn convert_pass(&self, encrypt: bool) -> Result<(), Failure> {
        self.drop_unfinished_copies().await?;
        let files = self.files_to_convert(encrypt).await?;
        tracing::info!(files = files.len(), encrypt, "converting files in Drive");
        let (mut failed, mut in_a_row) = (0, 0);
        for id in &files {
            match self.convert_file(id, encrypt).await {
                Ok(()) => in_a_row = 0,
                Err(Failure::Other(e)) => {
                    tracing::warn!(error = %e, drive_id = id, "could not convert a file");
                    (failed, in_a_row) = (failed + 1, in_a_row + 1);
                    if in_a_row >= MAX_FAILURES_IN_A_ROW {
                        return Err(Failure::Other(e));
                    }
                }
                Err(e) => return Err(e),
            }
        }
        if encrypt {
            self.encrypt_old_backups().await?;
        }
        if failed > 0 {
            return Err(Failure::Other(AppError::Storage(format!(
                "{failed} files could not be converted, will try again"
            ))));
        }
        // What was posted meanwhile, by a page that started before the setting changed.
        if !self.files_to_convert(encrypt).await?.is_empty() {
            self.conversion_wake.notify_one();
            return Ok(());
        }
        sqlx::query("UPDATE drive_encryption SET converting = 0 WHERE enabled = ?")
            .bind(encrypt)
            .execute(&self.db)
            .await?;
        tracing::info!("all files in Drive are converted");
        Ok(())
    }

    /// Fails when the owner stopped it or changed the setting, or when space runs out.
    async fn may_go_on(&self, encrypt: bool, size: u64) -> Result<(), Failure> {
        let settings = self.settings().await?;
        if !settings.converting || settings.enabled != encrypt {
            return Err(Failure::Stopped);
        }
        match self.free_space().await? {
            Some(free) if free < size + KEEP_FREE => Err(Failure::NoSpace),
            _ => Ok(()),
        }
    }

    async fn convert_file(&self, id: &str, encrypt: bool) -> Result<(), Failure> {
        let Some(meta) = self.metadata(id).await?.filter(|m| !m.trashed) else {
            tracing::warn!(drive_id = id, "a file to convert is not in Drive any more");
            self.left_alone.lock().await.insert(id.to_string());
            return Ok(());
        };
        let old = self.encrypted_file(id).await?;
        let size = match &old {
            Some(file) => self.encrypted_size(id, file).await?,
            None => meta
                .size
                .as_deref()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| AppError::Storage("Drive gave no size".into()))?,
        };
        self.may_go_on(encrypt, size).await?;

        let new_id = self.new_id("files").await?;
        sqlx::query("INSERT INTO drive_conversions (old_id, new_id) VALUES (?, ?)")
            .bind(id)
            .bind(&new_id)
            .execute(&self.db)
            .await?;
        let mime_type = old.as_ref().map_or(&meta.mime_type, |f| &f.mime_type);
        let seal = if encrypt {
            let seal = self
                .new_encrypted_file(&new_id, mime_type, Some(size))
                .await?;
            // Drive will only know that of the encrypted file.
            if let Some(md5) = old.as_ref().map_or(&meta.md5, |f| &f.md5) {
                self.remember_content_md5(&new_id, md5).await?;
            }
            Some(seal)
        } else {
            None
        };
        // Beside the original, also when someone moved or renamed it in Drive.
        let parent = match meta.parents.first() {
            Some(parent) => parent.clone(),
            None => {
                self.folder(&Folder::Unposted, &mut Default::default())
                    .await?
            }
        };
        let copy = Copy {
            metadata: json!({
                "id": new_id,
                "name": converted_name(&meta.name, encrypt),
                "parents": [parent],
            }),
            mime_type,
            seal: seal.as_ref(),
            size,
        };
        let original = self
            .content(id, old.as_ref().map(|f| &f.seal), size)
            .await?;
        if let Err(e) = self.store_checked(copy, paced(original)).await {
            self.drop_unfinished_copies().await?;
            return Err(e.into());
        }
        self.take_place(id, &new_id, encrypt, !meta.parents.is_empty())
            .await?;
        Ok(())
    }

    /// The photo, video or database in a file, whichever way it is stored.
    async fn content(
        &self,
        id: &str,
        seal: Option<&Seal>,
        size: u64,
    ) -> Result<futures_util::stream::BoxStream<'static, io::Result<Bytes>>, AppError> {
        Ok(match seal {
            Some(seal) => self.opened_bytes(id, seal, 0..size, size).await?.boxed(),
            // An empty file has no first byte to ask for.
            None if size == 0 => futures_util::stream::empty().boxed(),
            None => self
                .stored_bytes(id, 0..size)
                .await?
                .map_err(io::Error::other)
                .boxed(),
        })
    }

    /// Stores a file and returns its id once what is in Drive was read back, opened and found
    /// equal to `original`. Otherwise nothing is left of it.
    pub(super) async fn store_checked(
        &self,
        copy: Copy<'_>,
        original: impl Stream<Item = io::Result<Bytes>> + Send + 'static,
    ) -> Result<String, AppError> {
        let sent = Passed::default();
        let watch = sent.clone();
        let original = Box::pin(original.inspect_ok(move |bytes| watch.add(bytes)));
        let id = match copy.seal {
            Some(seal) => {
                let body = reqwest::Body::wrap_stream(pieces::seal(seal, original));
                let size = seal.stored_size(copy.size);
                self.upload(copy.metadata, SEALED_MIME, body, Some(size))
                    .await?
            }
            None => {
                let body = reqwest::Body::wrap_stream(original);
                self.upload(copy.metadata, copy.mime_type, body, Some(copy.size))
                    .await?
            }
        };

        let stored = Passed::default();
        let read = async {
            let mut content = self.content(&id, copy.seal, copy.size).await?;
            while let Some(part) = content.next().await {
                stored.add(&part.map_err(|e| AppError::Storage(format!("read-back: {e}")))?);
            }
            Ok::<_, AppError>(())
        };
        let problem = match read.await {
            Ok(()) if stored.result() == sent.result() && sent.result().1 == copy.size => {
                return Ok(id);
            }
            Ok(()) => "it differs from the original".to_string(),
            Err(e) => e.to_string(),
        };
        self.delete_file(&id).await?;
        Err(AppError::Storage(format!(
            "a copy in Drive was removed: {problem}"
        )))
    }

    /// The album uses the copy from here on. In one step, so that no file is ever without a place.
    async fn take_place(
        &self,
        old_id: &str,
        new_id: &str,
        encrypted: bool,
        in_known_folder: bool,
    ) -> Result<(), AppError> {
        // Filing must not see half of it, or link to the original while it goes away.
        let _no_filing = self.sync_lock.lock().await;
        let mut tx = self.db.begin().await?;
        let mut used = 0;
        for sql in [
            "UPDATE moments SET object_key = ?2 WHERE object_key = ?1",
            "UPDATE moments SET thumb_object_key = ?2 WHERE thumb_object_key = ?1",
        ] {
            let done = sqlx::query(sql)
                .bind(old_id)
                .bind(new_id)
                .execute(&mut *tx)
                .await?;
            used += done.rows_affected();
        }
        sqlx::query("DELETE FROM drive_conversions WHERE old_id = ?")
            .bind(old_id)
            .execute(&mut *tx)
            .await?;
        // Deleted while it was copied: the original is taken care of, and the copy is too much.
        let too_much = if used == 0 { new_id } else { old_id };
        sqlx::query("INSERT OR IGNORE INTO drive_pending_deletes (drive_id) VALUES (?)")
            .bind(too_much)
            .execute(&mut *tx)
            .await?;
        if used == 0 {
            tx.commit().await?;
            return Ok(());
        }
        for sql in [
            "UPDATE uploads SET object_key = ?2 WHERE object_key = ?1",
            "UPDATE uploads SET thumb_object_key = ?2 WHERE thumb_object_key = ?1",
            "UPDATE drive_uploads SET drive_id = ?2 WHERE drive_id = ?1",
            // A shortcut cannot be pointed at another file, so filing makes new ones.
            "INSERT OR IGNORE INTO drive_pending_deletes (drive_id)
             SELECT s.drive_id FROM drive_shortcuts s JOIN moments m ON m.id = s.moment_id
             WHERE m.object_key = ?2",
            "DELETE FROM drive_shortcuts
             WHERE moment_id IN (SELECT id FROM moments WHERE object_key = ?2)",
        ] {
            sqlx::query(sql)
                .bind(old_id)
                .bind(new_id)
                .execute(&mut *tx)
                .await?;
        }
        // Filed where the original was. The original's own row goes, so that also a thumbnail is
        // moved to the trash and not deleted for good.
        if in_known_folder {
            let filed: Option<(String, Option<String>)> =
                sqlx::query_as("SELECT folder_key, name FROM drive_files WHERE drive_id = ?")
                    .bind(old_id)
                    .fetch_optional(&mut *tx)
                    .await?;
            if let Some((folder_key, name)) = filed {
                sqlx::query(
                    "INSERT INTO drive_files (drive_id, folder_key, name) VALUES (?, ?, ?)",
                )
                .bind(new_id)
                .bind(folder_key)
                .bind(name.map(|n| converted_name(&n, encrypted)))
                .execute(&mut *tx)
                .await?;
            }
        }
        sqlx::query("DELETE FROM drive_files WHERE drive_id = ?")
            .bind(old_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// A copy that never took the place of its original. The same id cannot be used again.
    async fn drop_unfinished_copies(&self) -> Result<(), AppError> {
        let copies: Vec<String> = sqlx::query_scalar("SELECT new_id FROM drive_conversions")
            .fetch_all(&self.db)
            .await?;
        for id in copies {
            self.delete_file(&id).await?;
            self.forget_encrypted_file(&id).await?;
            sqlx::query("DELETE FROM drive_conversions WHERE new_id = ?")
                .bind(&id)
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }
}

pub(super) fn converted_name(name: &str, encrypted: bool) -> String {
    let plain = name.strip_suffix(SEALED_SUFFIX).unwrap_or(name);
    if encrypted {
        format!("{plain}{SEALED_SUFFIX}")
    } else {
        plain.to_string()
    }
}
