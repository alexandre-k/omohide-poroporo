pub mod gdrive;
mod gdrive_album;
mod gdrive_backup;
mod gdrive_convert;
mod gdrive_direct;
mod gdrive_encryption;
mod gdrive_health;
mod gdrive_keys;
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

/// Notes down a deleted moment's files, in the transaction that deletes it. `sync_album` then
/// moves the photo to Drive's trash and deletes the thumbnail, and tries again what fails.
pub async fn queue_drive_removal(
    tx: &mut SqliteConnection,
    moment: &MomentRow,
) -> Result<(), sqlx::Error> {
    if moment.storage_backend != StorageBackendKind::GDrive.as_str() {
        return Ok(());
    }
    for key in [Some(&moment.object_key), moment.thumb_object_key.as_ref()] {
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
        .flat_map(|m| [Some(m.object_key.clone()), m.thumb_object_key.clone()])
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
