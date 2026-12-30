//! Brings files from before in line with the encryption setting, one after the other: by itself
//! when encryption is on, and when an owner asked for it to get them back as they were.
//!
//! Nobody should notice. It keeps to a small part of the line, and nearly stops while someone
//! looks at photos or sends new ones.
//!
//! Drive cannot change a file in place without losing the old one, so each file is copied under a
//! new id, read back, opened and compared with the original. Only then the database points to the
//! copy, in one step, and the original goes to Drive's trash. It can stop anywhere: what was done
//! stays done, and a copy that was not finished is thrown away.

use std::{
    collections::HashSet,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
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

/// While nobody uses the album. 100 GB take about seven hours: each byte goes to Drive and back.
const BYTES_PER_SECOND: u64 = 8_000_000;
/// While someone does. Enough to keep Drive from giving up on a file that is half sent.
const BYTES_PER_SECOND_IN_USE: u64 = 250_000;
/// How long someone counts as using it after a photo was read or a file arrived here.
const IN_USE_FOR: Duration = Duration::from_secs(10);
/// A phone sends to Drive directly, often through the same line at home, and is not heard here
/// until it is done. This much a second is assumed, up to an hour.
const PHONE_BYTES_PER_SECOND: u64 = 1_000_000;
const UPLOADING_FOR_AT_MOST: Duration = Duration::from_secs(3600);
/// Shorter waits than this would not be exact.
const SHORTEST_WAIT: Duration = Duration::from_millis(10);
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

/// Knows whether someone is using the album right now.
#[derive(Clone)]
pub(super) struct Family {
    start: Instant,
    /// In milliseconds after `start`.
    until: Arc<AtomicU64>,
    /// When the next piece of background work may go on. One for all of it, so that converting
    /// and checking at the same time take no more of the line than one of them.
    next: Arc<Mutex<Instant>>,
}

impl Default for Family {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            until: Arc::default(),
            next: Arc::new(Mutex::new(Instant::now())),
        }
    }
}

impl Family {
    pub fn is_waiting(&self) {
        self.uses_it_for(IN_USE_FOR);
    }

    pub fn is_uploading(&self, bytes: u64) {
        let time = IN_USE_FOR + Duration::from_secs(bytes / PHONE_BYTES_PER_SECOND);
        self.uses_it_for(time.min(UPLOADING_FOR_AT_MOST));
    }

    fn uses_it_for(&self, time: Duration) {
        let until = (self.start.elapsed() + time).as_millis() as u64;
        self.until.fetch_max(until, Ordering::Relaxed);
    }

    fn is_there(&self) -> bool {
        (self.start.elapsed().as_millis() as u64) < self.until.load(Ordering::Relaxed)
    }

    /// How long background work has to wait after this many bytes.
    fn wait_after(&self, bytes: u64) -> Duration {
        let speed = match self.is_there() {
            true => BYTES_PER_SECOND_IN_USE,
            false => BYTES_PER_SECOND,
        };
        let now = Instant::now();
        let mut next = self.next.lock().expect("never poisoned");
        *next = now.max(*next) + Duration::from_micros(bytes * 1_000_000 / speed);
        *next - now
    }
}

/// Holds a stream back to what the family can spare. Looks at every piece anew, so it makes way
/// in the middle of a long video too.
pub(super) fn paced<S: Stream<Item = io::Result<Bytes>>>(
    body: S,
    family: Family,
) -> impl Stream<Item = io::Result<Bytes>> {
    body.then(move |part| {
        let bytes = part.as_ref().map_or(0, |bytes| bytes.len() as u64);
        let wait = family.wait_after(bytes);
        async move {
            if wait >= SHORTEST_WAIT {
                tokio::time::sleep(wait).await;
            }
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

/// What is wrong with a file, as SQL over its Drive id. `?1`: whether it should be encrypted.
/// Which of the album's keys it has makes no difference: they all open.
const NOT_IN_LINE: &str =
    "?1 != EXISTS (SELECT 1 FROM drive_encrypted_files e WHERE e.drive_id = id)";

/// A key with a slash was reserved but never uploaded.
const FILES: &str = "SELECT m.id AS moment_id, m.created_at, m.object_key AS id FROM moments m
     WHERE m.storage_backend = 'gdrive' AND m.object_key NOT LIKE '%/%'
     UNION ALL
     SELECT m.id, m.created_at, m.thumb_object_key FROM moments m
     WHERE m.storage_backend = 'gdrive' AND m.thumb_object_key NOT LIKE '%/%'
     UNION ALL
     SELECT m.id, m.created_at, m.screen_object_key FROM moments m
     WHERE m.storage_backend = 'gdrive' AND m.screen_object_key NOT LIKE '%/%'";

impl GDriveStorage {
    /// How many photos and videos are not as the setting wants them.
    pub(super) async fn moments_to_convert(&self, encrypt: bool) -> Result<i64, AppError> {
        let files = self.not_in_line(encrypt).await?;
        let moments: HashSet<_> = files.into_iter().map(|(moment, _)| moment).collect();
        Ok(moments.len() as i64)
    }

    async fn files_to_convert(&self, encrypt: bool) -> Result<Vec<String>, AppError> {
        let files = self.not_in_line(encrypt).await?;
        Ok(files.into_iter().map(|(_, id)| id).collect())
    }

    /// (moment, Drive id), oldest first, without files that are gone from Drive.
    async fn not_in_line(&self, encrypt: bool) -> Result<Vec<(String, String)>, AppError> {
        let files: Vec<(String, String)> = sqlx::query_as(&format!(
            "SELECT moment_id, id FROM ({FILES}) WHERE {NOT_IN_LINE}
             ORDER BY created_at, moment_id"
        ))
        .bind(encrypt)
        .fetch_all(&self.db)
        .await?;
        let gone = self.left_alone.lock().await;
        Ok(files
            .into_iter()
            .filter(|(_, id)| !gone.contains(id))
            .collect())
    }

    /// One pass over everything that is not in line.
    pub(super) async fn convert_files(&self) -> Result<(), AppError> {
        let _one_at_a_time = self.conversion_lock.lock().await;
        if !self.keys_settled.load(Ordering::Relaxed) {
            self.keep_album_keys().await?;
        }
        let settings = self.settings().await?;
        let encrypt = settings.enabled;
        // With encryption on, a file that is not encrypted never has to wait for an owner: it may
        // come from a page that was open since before.
        if !settings.converting && !(encrypt && !self.files_to_convert(true).await?.is_empty()) {
            *self.conversion_trouble.lock().await = None;
            return Ok(());
        }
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
        if settings.enabled != encrypt || !(encrypt || settings.converting) {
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
        if let Err(e) = self
            .store_checked(copy, paced(original, self.family.clone()))
            .await
        {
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
            let content = self.content(&id, copy.seal, copy.size).await?;
            let mut content = Box::pin(paced(content, self.family.clone()));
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
            "UPDATE moments SET screen_object_key = ?2 WHERE screen_object_key = ?1",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn it_makes_way_for_the_family_in_the_middle_of_a_file() {
        let family = Family::default();
        let part = || Ok(Bytes::from(vec![0; 100_000]));
        let mut body = Box::pin(paced(
            futures_util::stream::iter([part(), part(), part()]),
            family.clone(),
        ));
        let mut next = async || {
            let start = Instant::now();
            body.next().await.unwrap().unwrap();
            start.elapsed().as_millis()
        };
        assert!((12..200).contains(&next().await));
        family.is_waiting();
        assert!(next().await >= 400);
        // Nobody is there any more.
        family.until.store(0, Ordering::Relaxed);
        assert!((12..200).contains(&next().await));
    }

    #[test]
    fn a_long_video_on_its_way_from_a_phone_counts_until_it_is_there() {
        let family = Family::default();
        assert!(!family.is_there());
        family.is_uploading(300_000_000);
        // Looking at a photo meanwhile does not end it.
        family.is_waiting();
        let until = family.until.load(Ordering::Relaxed);
        assert!((310_000..311_000).contains(&until), "{until}");
        family.is_uploading(u64::MAX);
        assert!(family.until.load(Ordering::Relaxed) < 3_601_000);
    }
}
