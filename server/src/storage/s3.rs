use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use aws_config::Region;
use aws_sdk_s3::{Client, presigning::PresigningConfig, primitives::ByteStream};
use axum::{
    body::{Body, to_bytes},
    http::{StatusCode, header},
    response::Response,
};

use crate::{
    config::{S3Config, StorageBackendKind},
    error::AppError,
};

use super::{StorageProvider, UploadHint, UploadTarget};

const MAX_PROXY_BYTES: usize = 32 * 1024 * 1024;

pub struct S3Storage {
    cfg: S3Config,
    client: Client,
}

impl S3Storage {
    pub async fn new(cfg: S3Config) -> Result<Self> {
        let mut loader = aws_config::from_env().region(Region::new(cfg.region.clone()));
        if let Some(endpoint) = &cfg.endpoint_url {
            loader = loader.endpoint_url(endpoint.clone());
        }
        let shared = loader.load().await;
        let s3_cfg = aws_sdk_s3::config::Builder::from(&shared)
            .force_path_style(cfg.force_path_style)
            .build();
        let client = Client::from_conf(s3_cfg);

        Ok(Self { cfg, client })
    }

    fn full_key(&self, key: &str) -> String {
        let trimmed = key.trim_start_matches('/');
        if self.cfg.prefix.is_empty() || trimmed.starts_with(&format!("{}/", self.cfg.prefix)) {
            trimmed.to_string()
        } else {
            format!("{}/{trimmed}", self.cfg.prefix)
        }
    }
}

#[async_trait]
impl StorageProvider for S3Storage {
    fn backend_kind(&self) -> StorageBackendKind {
        StorageBackendKind::S3
    }

    async fn prepare_upload(
        &self,
        _upload_id: &str,
        object_key: &str,
        mime_type: &str,
        _is_thumb: bool,
    ) -> Result<UploadTarget, AppError> {
        let key = self.full_key(object_key);
        let presign = PresigningConfig::expires_in(Duration::from_secs(self.cfg.presign_ttl_secs))
            .map_err(|e| AppError::Storage(format!("S3 presign config failed: {e}")))?;

        let req = self
            .client
            .put_object()
            .bucket(&self.cfg.bucket)
            .key(&key)
            .content_type(mime_type)
            .presigned(presign)
            .await
            .map_err(|e| AppError::Storage(format!("S3 presign PUT failed: {e}")))?;

        Ok(UploadTarget::PresignedPut {
            upload_url: req.uri().to_string(),
            content_type: mime_type.to_string(),
        })
    }

    async fn put_object(
        &self,
        hint: &UploadHint,
        body: Body,
        _content_length: Option<u64>,
    ) -> Result<String, AppError> {
        // Browsers PUT straight to S3 with a presigned URL, so only small bodies come here.
        let data = to_bytes(body, MAX_PROXY_BYTES)
            .await
            .map_err(|e| AppError::BadRequest(format!("Could not read upload: {e}")))?;
        let key = self.full_key(&hint.object_key);
        self.client
            .put_object()
            .bucket(&self.cfg.bucket)
            .key(&key)
            .content_type(&hint.mime_type)
            .body(ByteStream::from(data))
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("S3 put_object failed: {e}")))?;
        Ok(key)
    }

    async fn read_object_response(
        &self,
        object_key: &str,
        _mime_type: &str,
        _range_header: Option<&str>,
        save_as: Option<&str>,
    ) -> Result<Response, AppError> {
        let key = self.full_key(object_key);
        let presign = PresigningConfig::expires_in(Duration::from_secs(self.cfg.presign_ttl_secs))
            .map_err(|e| AppError::Storage(format!("S3 presign config failed: {e}")))?;

        let req = self
            .client
            .get_object()
            .bucket(&self.cfg.bucket)
            .key(&key)
            .set_response_content_disposition(save_as.map(super::attachment))
            .presigned(presign)
            .await
            .map_err(|e| AppError::Storage(format!("S3 presign GET failed: {e}")))?;

        Response::builder()
            .status(StatusCode::FOUND)
            .header(header::LOCATION, req.uri().to_string())
            .header(header::CACHE_CONTROL, "private, max-age=300")
            .body(Body::empty())
            .map_err(|e| AppError::Internal(anyhow::anyhow!("redirect response failed: {e}")))
    }

    async fn delete_object(&self, object_key: &str) -> Result<(), AppError> {
        let key = self.full_key(object_key);
        self.client
            .delete_object()
            .bucket(&self.cfg.bucket)
            .key(&key)
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("S3 delete_object failed: {e}")))?;
        Ok(())
    }
}
