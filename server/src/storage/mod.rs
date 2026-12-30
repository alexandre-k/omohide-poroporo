pub mod gdrive;
mod gdrive_album;
mod gdrive_backup;
mod gdrive_check;
mod gdrive_convert;
mod gdrive_direct;
mod gdrive_direct_reading;
mod gdrive_encryption;
mod gdrive_health;
mod gdrive_keys;
pub mod gdrive_viewer;
pub mod s3;

use std::{sync::Arc, time::Duration};

use anyhow::Result;
use async_trait::async_trait;
use axum::{body::Body, response::Response};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use tokio::sync::Notify;

use crate::{
    backup::BackupStore,
    config::{Config, StorageBackendKind},
    db::MomentRow,
    encryption::Seal,
    error::AppError,
};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum UploadTarget {
    Proxy {
        upload_url: String,
    },
    PresignedPut {
        upload_url: String,
        content_type: String,
    },
    /// The browser PUTs the file there, with a Content-Range, and goes on where it stopped after
    /// asking `POST /api/uploads/{id}/resume`.
    Direct {
        upload_url: String,
        /// Takes the same file through this server, for a browser that cannot reach the other
        /// address.
        fallback_url: String,
        /// The browser encrypts the file for that address. The fallback takes it as it is.
        #[serde(skip_serializing_if = "Option::is_none")]
        encryption: Option<FileKey>,
    },
}

/// What a browser needs to encrypt one file (src/upload/encrypt.ts), in Base64.
#[derive(Debug, Clone, Serialize)]
pub struct FileKey {
    /// The first bytes of the encrypted file.
    header: String,
    /// Opens this one file, which the browser has anyway.
    key: String,
}

impl From<Seal> for FileKey {
    fn from(seal: Seal) -> Self {
        Self {
            header: STANDARD.encode(seal.header),
            key: STANDARD.encode(seal.key.0),
        }
    }
}

/// A file the browser sends straight to the storage service.
#[derive(Debug, Clone, Copy)]
pub struct DirectUpload<'a> {
    pub object_key: &'a str,
    pub mime_type: &'a str,
    pub size: u64,
    /// The site the browser sends it from.
    pub browser_origin: &'a str,
}

pub enum DirectState {
    /// The service has the whole file.
    Stored,
    /// The bytes from `received` on are still to be sent. The address is a secret of whoever
    /// uploads the file: with it, anyone could send it.
    Open {
        upload_url: String,
        /// Of the encrypted file, when there is a seal.
        received: u64,
        seal: Option<Seal>,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct EncryptionStatus {
    /// New files are encrypted, and older ones one by one.
    pub enabled: bool,
    /// Files from before are being brought in line with that.
    pub converting: bool,
    /// The public part of the owner's key, to compare with a copy of it.
    pub key: String,
    pub key_change: Option<KeyChange>,
    /// Photos and videos in the album, and how many of them are encrypted.
    pub total: i64,
    pub encrypted: i64,
    /// Photos and videos that are not as the setting wants them.
    pub left: i64,
    /// Why converting does not go on.
    pub trouble: Option<ConversionTrouble>,
}

/// A new owner's key was put in front of the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyChange {
    Running,
    /// The old key is not needed any more.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionTrouble {
    /// Too little is left for the copies.
    Space,
    /// Drive refused something. It is tried again.
    Drive,
}

/// Files that the storage service cannot look into.
#[async_trait]
pub trait FileEncryption: Send + Sync {
    async fn encrypts_new_files(&self) -> Result<bool, AppError>;
    async fn status(&self) -> Result<EncryptionStatus, AppError>;
    async fn set_enabled(&self, enabled: bool) -> Result<(), AppError>;
    async fn set_converting(&self, converting: bool) -> Result<(), AppError>;
    /// The MD5 of what is in an encrypted file. The service only knows that of the outside.
    async fn remember_md5(&self, object_key: &str, md5: &str) -> Result<(), AppError>;
    /// Finishes a change of the key, then goes through the files that are not as the setting
    /// wants them.
    async fn convert(&self) -> Result<(), AppError>;
    /// Returns when it is worth calling `convert`.
    async fn work_to_do(&self);

    /// The running check, or the last one.
    async fn check_report(&self) -> Result<Option<CheckReport>, AppError>;
    /// Starts anew when one is running. `everything`: every photo and video, not only a few.
    async fn start_check(&self, everything: bool) -> Result<(), AppError>;
    async fn stop_check(&self) -> Result<(), AppError>;
    /// Goes on with the check that was started, if there is one. Only reads.
    async fn run_check(&self) -> Result<(), AppError>;
    /// Returns when it is worth calling `run_check`.
    async fn check_to_do(&self);
}

/// What a check found so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckReport {
    /// Every photo and video, not only a few.
    pub everything: bool,
    pub started_at: i64,
    /// None: it is running.
    pub finished_at: Option<i64>,
    /// Drive does not answer. It goes on later.
    pub waiting: bool,
    pub keys: Option<KeysFound>,
    pub backup: Option<BackupFound>,
    /// The day of the copy, like 2026-12-30.
    pub backup_day: Option<String>,
    pub files: FilesFound,
}

/// Photos and videos, counted by what was found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FilesFound {
    pub total: i64,
    /// Not looked at yet, or never when it was stopped.
    pub left: i64,
    pub same: i64,
    pub opens: i64,
    pub not_encrypted: i64,
    pub unread: i64,
    /// Everything that is wrong, and the first of them.
    pub bad: i64,
    pub bad_files: Vec<BadFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct BadFile {
    pub moment_id: String,
    pub media_type: String,
    pub captured_at: i64,
    pub found: FileFound,
}

/// The owner's key and the album's keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum KeysFound {
    /// It opens the album's keys here and in Drive, and none is missing there.
    Ok,
    /// Nothing was ever encrypted.
    NotUsed,
    /// The file with the album's keys is not in Drive.
    Missing,
    /// The file is there and does not open.
    DoesNotOpen,
    /// It opens, but photos need a key that is not in it.
    Incomplete,
    /// Those in the database do not open, or not all are there.
    DatabaseDiffers,
}

/// The newest copy of the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum BackupFound {
    Ok,
    /// There is none.
    Missing,
    /// Good, but no newer one was made.
    Old,
    DoesNotOpen,
    Damaged,
    /// Posts, their keys or the family are not in it.
    Incomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FileFound {
    /// It opens and is the original, byte for byte.
    Same,
    /// It opens to its end, and nothing is known of the original to compare it with.
    Opens,
    NotEncrypted,
    /// Drive did not hand it over, several times.
    Unread,
    Missing,
    /// Drive deletes it after 30 days.
    InTrash,
    /// Changed, cut short, or not an encrypted file.
    Damaged,
    /// Made with a key that the album does not have.
    OtherKey,
    /// Another encrypted file is in its place, or its first bytes changed.
    OtherFile,
    /// It opens and is not the original.
    Differs,
}

/// What a look at the storage service found.
#[derive(Debug, PartialEq, Eq)]
pub enum StorageCheck {
    /// `free`: bytes left, None when there is no limit.
    Works { free: Option<u64> },
    /// It turned the server's login down, and will until someone makes a new one.
    Refused,
    /// No answer, or an error that may pass.
    Unreachable,
}

/// The space of the whole account with the storage service, which other things use as well, in
/// bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quota {
    /// What the current plan holds. None: no limit.
    pub limit: Option<u64>,
    /// With the trash.
    pub used: u64,
    pub trash: u64,
}

impl Quota {
    /// None: no limit.
    pub fn free(&self) -> Option<u64> {
        self.limit.map(|limit| limit.saturating_sub(self.used))
    }
}

#[async_trait]
pub trait DirectUploads: Send + Sync {
    /// Opens an upload, or goes on with the one opened for the same key before.
    async fn open(&self, upload: &DirectUpload<'_>) -> Result<DirectState, AppError>;

    /// The identifier to persist, once the service has the file that was announced. None when it
    /// has not, or has another one.
    async fn confirm(&self, upload: &DirectUpload<'_>) -> Result<Option<String>, AppError>;
}

/// An encrypted file that a browser loads and opens itself (src/direct/).
#[derive(Clone, Serialize)]
pub struct DirectFile {
    /// Good for nothing without the token.
    pub url: String,
    /// Opens the encrypted files that are shared with the view-only account, still encrypted.
    pub token: String,
    /// In seconds.
    pub expires_in: i64,
    /// Where the first piece begins, behind the header.
    pub start: u64,
    /// Opens the pieces of this one file. In Base64.
    pub key: String,
    /// Of the photo or video itself.
    pub size: u64,
    pub mime_type: String,
}

pub enum DirectRead {
    Yes(DirectFile),
    /// After `make_viewable`.
    NotYet,
    No,
}

#[async_trait]
pub trait DirectReads: Send + Sync {
    /// Whether every photo and video is encrypted, and is to stay so.
    async fn is_ready(&self) -> Result<bool, AppError>;
    async fn open(&self, object_key: &str) -> Result<DirectRead, AppError>;
    async fn make_viewable(&self, object_key: &str) -> Result<(), AppError>;
    /// Fails when the view-only account does not work.
    async fn try_out(&self) -> Result<(), AppError>;
}

#[derive(Debug, Clone)]
pub struct UploadHint {
    pub object_key: String,
    pub mime_type: String,
    pub is_thumb: bool,
}

#[async_trait]
pub trait StorageProvider: Send + Sync {
    fn backend_kind(&self) -> StorageBackendKind;

    /// Returns instructions for how the browser should upload bytes.
    /// - Google Drive: proxy PUT to our Rust server (streams into resumable Drive upload). Used for
    ///   thumbnails, and for files when `direct_uploads` cannot be.
    /// - AWS S3: presigned PUT URL (direct browser -> S3).
    async fn prepare_upload(
        &self,
        upload_id: &str,
        object_key: &str,
        mime_type: &str,
        is_thumb: bool,
    ) -> Result<UploadTarget, AppError>;

    /// Stores a request body (used by proxy mode in Google Drive backend), streaming it so a
    /// long video never has to fit in memory.
    /// Returns the provider-specific object identifier/key to persist.
    async fn put_object(
        &self,
        hint: &UploadHint,
        body: Body,
        content_length: Option<u64>,
    ) -> Result<String, AppError>;

    /// Builds an HTTP response for reading an object (stream/proxy for Drive, 302 presigned GET for S3).
    /// With `save_as` the browser saves it under that name instead of showing it.
    async fn read_object_response(
        &self,
        object_key: &str,
        mime_type: &str,
        range_header: Option<&str>,
        save_as: Option<&str>,
    ) -> Result<Response, AppError>;

    /// For good, without a trash to get it back from.
    async fn delete_object(&self, object_key: &str) -> Result<(), AppError>;

    /// The MD5 of a stored file, in hex. None when the service does not know it, or the file is
    /// gone.
    async fn stored_md5(&self, _object_key: &str) -> Result<Option<String>, AppError> {
        Ok(None)
    }

    /// Brings the folders a person can browse in line with the database. Only Google Drive has
    /// such folders. Safe to repeat, and to interrupt.
    async fn sync_album(&self) -> Result<(), AppError> {
        Ok(())
    }

    /// None: files come through this server, or `prepare_upload` gives a presigned address.
    fn direct_uploads(&self) -> Option<&dyn DirectUploads> {
        None
    }

    /// None: files are read through this server, or `read_object_response` sends the browser to a
    /// presigned address.
    fn direct_reads(&self) -> Option<&dyn DirectReads> {
        None
    }

    /// Where the daily copy of the database goes. None: this backend holds no copies.
    fn backup_store(&self) -> Option<&dyn BackupStore> {
        None
    }

    /// None: there is no key, or this backend cannot do it.
    fn encryption(&self) -> Option<&dyn FileEncryption> {
        None
    }

    /// Asks the service whether it works. None: this backend is not checked.
    async fn check(&self) -> Option<StorageCheck> {
        None
    }

    /// The space as of a few minutes ago. None: this backend never fills up.
    async fn quota(&self) -> Result<Option<Quota>, AppError> {
        Ok(None)
    }
}

/// How long until `sync_album` tries again what failed.
const SYNC_RETRY: Duration = Duration::from_secs(10 * 60);

/// Runs `sync_album` at the start, whenever `wake` is notified, and every now and then. A post
/// never waits for it.
pub fn spawn_album_sync(storage: Arc<dyn StorageProvider>, wake: Arc<Notify>) {
    tokio::spawn(async move {
        loop {
            if let Err(e) = storage.sync_album().await {
                tracing::warn!(error = %e, "could not update the album folders, will try again");
            }
            tokio::select! {
                _ = wake.notified() => {}
                _ = tokio::time::sleep(SYNC_RETRY) => {}
            }
        }
    });
}

/// Brings the files from before in line with the encryption setting, and goes on after a restart.
pub fn spawn_conversion(storage: Arc<dyn StorageProvider>) {
    tokio::spawn(async move {
        let Some(encryption) = storage.encryption() else {
            return;
        };
        loop {
            if let Err(e) = encryption.convert().await {
                tracing::warn!(error = %e, "could not convert all files, will try again");
            }
            tokio::select! {
                _ = encryption.work_to_do() => {}
                _ = tokio::time::sleep(SYNC_RETRY) => {}
            }
        }
    });
}

/// Checks when an owner asks for it, and goes on after a restart.
pub fn spawn_check(storage: Arc<dyn StorageProvider>) {
    tokio::spawn(async move {
        let Some(encryption) = storage.encryption() else {
            return;
        };
        loop {
            if let Err(e) = encryption.run_check().await {
                tracing::warn!(error = %e, "the check of the encryption waits, will go on later");
            }
            tokio::select! {
                _ = encryption.check_to_do() => {}
                _ = tokio::time::sleep(SYNC_RETRY) => {}
            }
        }
    });
}

/// Notes down a deleted moment's files, in the transaction that deletes it. `sync_album` then
/// moves the photo to Drive's trash and deletes its smaller copies, and tries again what fails.
pub async fn queue_drive_removal(
    tx: &mut SqliteConnection,
    moment: &MomentRow,
) -> Result<(), sqlx::Error> {
    if moment.storage_backend != StorageBackendKind::GDrive.as_str() {
        return Ok(());
    }
    for key in [
        Some(&moment.object_key),
        moment.thumb_object_key.as_ref(),
        moment.screen_object_key.as_ref(),
    ] {
        // A key with a slash was reserved but never uploaded.
        if let Some(key) = key.filter(|k| !k.contains('/')) {
            sqlx::query("INSERT OR IGNORE INTO drive_pending_deletes (drive_id) VALUES (?)")
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

/// S3 has no trash and no second try: what fails is logged and stays in the bucket.
pub fn spawn_s3_removal(storage: Arc<dyn StorageProvider>, moments: &[MomentRow]) {
    if storage.backend_kind() != StorageBackendKind::S3 {
        return;
    }
    let keys: Vec<String> = moments
        .iter()
        .filter(|m| m.storage_backend == StorageBackendKind::S3.as_str())
        .flat_map(|m| {
            let (thumb, screen) = (m.thumb_object_key.clone(), m.screen_object_key.clone());
            [Some(m.object_key.clone()), thumb, screen]
        })
        .flatten()
        .collect();
    tokio::spawn(async move {
        for key in keys {
            if let Err(e) = storage.delete_object(&key).await {
                tracing::warn!(error = %e, key, "a deleted photo is still in the bucket");
            }
        }
    });
}

/// The name a photo or video has in Drive and when it is saved: date, time and a few letters that
/// tell apart what was taken in the same minute.
pub fn file_name(captured_at: i64, moment_id: &str, mime: &str) -> String {
    gdrive_album::month_and_name(captured_at, moment_id, ext_from_mime(mime)).1
}

/// The header for `save_as`, which is plain ASCII.
fn attachment(file_name: &str) -> String {
    format!("attachment; filename=\"{file_name}\"")
}

pub fn ext_from_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        _ => "bin",
    }
}

pub async fn build_storage(
    config: &Config,
    http: reqwest::Client,
    db: SqlitePool,
) -> Result<Arc<dyn StorageProvider>> {
    match config.storage_backend {
        StorageBackendKind::GDrive => {
            let cfg = config
                .gdrive
                .clone()
                .expect("gdrive config must be present when STORAGE_BACKEND=gdrive");
            let storage = gdrive::GDriveStorage::new(cfg, http, db);
            storage.check_keys().await?;
            Ok(Arc::new(storage))
        }
        StorageBackendKind::S3 => {
            let cfg = config
                .s3
                .clone()
                .expect("s3 config must be present when STORAGE_BACKEND=s3");
            Ok(Arc::new(s3::S3Storage::new(cfg).await?))
        }
    }
}
