pub mod gdrive;
pub mod s3;

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use axum::{body::Body, response::Response};
use serde::Serialize;

use crate::{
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
}

#[derive(Debug, Clone)]
pub struct UploadHint {
    pub object_key: String,
    pub mime_type: String,
}

#[async_trait]
pub trait StorageProvider: Send + Sync {
    fn backend_kind(&self) -> StorageBackendKind;

    /// Returns instructions for how the browser should upload bytes.
    /// - Google Drive: proxy PUT to our Rust server (streams into resumable Drive upload).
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
}

pub async fn build_storage(
    config: &Config,
    http: reqwest::Client,
) -> Result<Arc<dyn StorageProvider>> {
    match config.storage_backend {
        StorageBackendKind::GDrive => {
            let cfg = config
                .gdrive
                .clone()
                .expect("gdrive config must be present when STORAGE_BACKEND=gdrive");
            Ok(Arc::new(gdrive::GDriveStorage::new(cfg, http)))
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
