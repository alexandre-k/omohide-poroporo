pub mod gdrive;
mod gdrive_album;
mod gdrive_backup;
mod gdrive_direct;
mod gdrive_health;
pub mod s3;

use std::{sync::Arc, time::Duration};

use anyhow::Result;
use async_trait::async_trait;
use axum::{body::Body, response::Response};
use serde::Serialize;
use sqlx::SqlitePool;
use tokio::sync::Notify;

use crate::{
    backup::BackupStore,
    config::{Config, StorageBackendKind},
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
    },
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

#[derive(Debug, PartialEq, Eq)]
pub enum DirectState {
    /// The service has the whole file.
    Stored,
    /// The bytes from `received` on are still to be sent. The address is a secret of whoever
    /// uploads the file: with it, anyone could send it.
    Open { upload_url: String, received: u64 },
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
    async fn read_object_response(
        &self,
        object_key: &str,
        mime_type: &str,
        range_header: Option<&str>,
    ) -> Result<Response, AppError>;

    async fn delete_object(&self, object_key: &str) -> Result<(), AppError>;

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

    /// Asks the service whether it works. None: this backend is not checked.
    async fn check(&self) -> Option<StorageCheck> {
        None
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
            Ok(Arc::new(gdrive::GDriveStorage::new(cfg, http, db)))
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
