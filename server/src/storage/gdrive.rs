use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::{
    config::{GDriveConfig, StorageBackendKind},
    error::AppError,
};

use super::{StorageProvider, UploadHint, UploadTarget};

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_API_URL: &str = "https://www.googleapis.com";

pub const GDRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

#[derive(Debug)]
struct CachedToken {
    access_token: String,
    expires_at: i64,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Debug, Deserialize)]
struct DriveFileMeta {
    id: String,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    files: Vec<DriveFileMeta>,
}

pub struct GDriveStorage {
    cfg: GDriveConfig,
    http: reqwest::Client,
    token_url: String,
    api_url: String,
    token_cache: Arc<Mutex<Option<CachedToken>>>,
    folder_cache: Arc<Mutex<HashMap<String, String>>>,
}

impl GDriveStorage {
    pub fn new(cfg: GDriveConfig, http: reqwest::Client) -> Self {
        Self {
            cfg,
            http,
            token_url: GOOGLE_TOKEN_URL.to_string(),
            api_url: GOOGLE_API_URL.to_string(),
            token_cache: Arc::new(Mutex::new(None)),
            folder_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Points the client at a fake Google API.
    #[cfg(test)]
    pub fn with_base_url(mut self, base: &str) -> Self {
        self.token_url = format!("{base}/token");
        self.api_url = base.to_string();
        self
    }

    fn files_url(&self) -> String {
        format!("{}/drive/v3/files", self.api_url)
    }

    fn upload_url(&self) -> String {
        format!(
            "{}/upload/drive/v3/files?uploadType=resumable",
            self.api_url
        )
    }

    async fn access_token(&self) -> Result<String, AppError> {
        let mut cache = self.token_cache.lock().await;
        let now = Utc::now().timestamp();
        if let Some(tok) = cache.as_ref()
            && tok.expires_at > now + 60
        {
            return Ok(tok.access_token.clone());
        }

        let form = [
            ("client_id", self.cfg.client_id.as_str()),
            ("client_secret", self.cfg.client_secret.as_str()),
            ("refresh_token", self.cfg.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ];

        let resp = self
            .http
            .post(&self.token_url)
            .form(&form)
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Google token refresh failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Google token refresh HTTP {status}: {body}"
            )));
        }

        let data: GoogleTokenResponse = resp
            .json()
            .await
            .map_err(|e| AppError::Storage(format!("Invalid Google token payload: {e}")))?;

        let expires_at = (Utc::now() + Duration::seconds(data.expires_in)).timestamp();
        *cache = Some(CachedToken {
            access_token: data.access_token.clone(),
            expires_at,
        });

        Ok(data.access_token)
    }

    async fn ensure_folder(&self, parent_id: &str, name: &str) -> Result<String, AppError> {
        let cache_key = format!("{parent_id}/{name}");
        if let Some(id) = self.folder_cache.lock().await.get(&cache_key).cloned() {
            return Ok(id);
        }

        let token = self.access_token().await?;
        let q = format!(
            "mimeType='application/vnd.google-apps.folder' and name='{}' and '{}' in parents and trashed=false",
            name.replace('\'', "\\'"),
            parent_id.replace('\'', "\\'")
        );

        let search_resp = self
            .http
            .get(self.files_url())
            .bearer_auth(&token)
            .query(&[
                ("q", q.as_str()),
                ("fields", "files(id)"),
                ("pageSize", "1"),
            ])
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Drive folder lookup failed: {e}")))?;

        if !search_resp.status().is_success() {
            let status = search_resp.status();
            let body = search_resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive folder lookup HTTP {status}: {body}"
            )));
        }

        let list: DriveFileList = search_resp
            .json()
            .await
            .map_err(|e| AppError::Storage(format!("Invalid Drive list response: {e}")))?;

        let folder_id = if let Some(existing) = list.files.into_iter().next() {
            existing.id
        } else {
            let create_body = serde_json::json!({
                "name": name,
                "mimeType": "application/vnd.google-apps.folder",
                "parents": [parent_id],
            });
            let create_resp = self
                .http
                .post(self.files_url())
                .bearer_auth(&token)
                .query(&[("fields", "id")])
                .json(&create_body)
                .send()
                .await
                .map_err(|e| AppError::Storage(format!("Drive folder create failed: {e}")))?;

            if !create_resp.status().is_success() {
                let status = create_resp.status();
                let body = create_resp.text().await.unwrap_or_default();
                return Err(AppError::Storage(format!(
                    "Drive folder create HTTP {status}: {body}"
                )));
            }

            let created: DriveFileMeta = create_resp.json().await.map_err(|e| {
                AppError::Storage(format!("Invalid Drive folder create response: {e}"))
            })?;
            created.id
        };

        self.folder_cache
            .lock()
            .await
            .insert(cache_key, folder_id.clone());
        Ok(folder_id)
    }

    async fn resolve_parent_and_filename(
        &self,
        object_key: &str,
    ) -> Result<(String, String), AppError> {
        let segments: Vec<&str> = object_key.split('/').filter(|s| !s.is_empty()).collect();
        let (filename, folders) = segments
            .split_last()
            .ok_or_else(|| AppError::BadRequest("Empty object key".into()))?;

        let mut parent_id = self.cfg.root_folder_id.clone();
        for folder in folders {
            parent_id = self.ensure_folder(&parent_id, folder).await?;
        }
        Ok((parent_id, (*filename).to_string()))
    }
}

#[async_trait]
impl StorageProvider for GDriveStorage {
    fn backend_kind(&self) -> StorageBackendKind {
        StorageBackendKind::GDrive
    }

    async fn prepare_upload(
        &self,
        upload_id: &str,
        _object_key: &str,
        _mime_type: &str,
        is_thumb: bool,
    ) -> Result<UploadTarget, AppError> {
        let upload_url = if is_thumb {
            format!("/api/uploads/{upload_id}/thumb")
        } else {
            format!("/api/uploads/{upload_id}/content")
        };
        Ok(UploadTarget::Proxy { upload_url })
    }

    async fn put_object(
        &self,
        hint: &UploadHint,
        body: Body,
        content_length: Option<u64>,
    ) -> Result<String, AppError> {
        let (parent_id, filename) = self.resolve_parent_and_filename(&hint.object_key).await?;
        let token = self.access_token().await?;

        let metadata = serde_json::json!({
            "name": filename,
            "parents": [parent_id],
        });

        let mut init_req = self
            .http
            .post(self.upload_url())
            .bearer_auth(&token)
            .header("X-Upload-Content-Type", &hint.mime_type);
        if let Some(len) = content_length {
            init_req = init_req.header("X-Upload-Content-Length", len);
        }
        let init_resp = init_req
            .json(&metadata)
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Drive resumable init failed: {e}")))?;

        if !init_resp.status().is_success() {
            let status = init_resp.status();
            let body = init_resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive resumable init HTTP {status}: {body}"
            )));
        }

        let session_uri = init_resp
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                AppError::Storage("Drive did not return resumable Location header".into())
            })?
            .to_string();

        let mut put_req = self
            .http
            .put(session_uri)
            .header(header::CONTENT_TYPE, &hint.mime_type);
        if let Some(len) = content_length {
            put_req = put_req.header(header::CONTENT_LENGTH, len);
        }
        let put_resp = put_req
            .body(reqwest::Body::wrap_stream(body.into_data_stream()))
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Drive resumable upload failed: {e}")))?;

        if !put_resp.status().is_success() {
            let status = put_resp.status();
            let body = put_resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive resumable upload HTTP {status}: {body}"
            )));
        }

        let meta: DriveFileMeta = put_resp
            .json()
            .await
            .map_err(|e| AppError::Storage(format!("Invalid Drive file metadata response: {e}")))?;

        Ok(meta.id)
    }

    async fn read_object_response(
        &self,
        object_key: &str,
        mime_type: &str,
        range_header: Option<&str>,
    ) -> Result<Response, AppError> {
        let token = self.access_token().await?;
        let url = format!("{}/{object_key}?alt=media", self.files_url());

        let mut req = self.http.get(url).bearer_auth(&token);
        if let Some(range) = range_header {
            req = req.header(header::RANGE, range);
        }

        let upstream = req
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Drive media download failed: {e}")))?;

        let status =
            StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        if !upstream.status().is_success() && status != StatusCode::PARTIAL_CONTENT {
            let body = upstream.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive download HTTP {status}: {body}"
            )));
        }

        let mut builder = Response::builder().status(status);
        let content_type = upstream
            .headers()
            .get(header::CONTENT_TYPE)
            .cloned()
            .unwrap_or_else(|| {
                HeaderValue::from_str(mime_type)
                    .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"))
            });
        builder = builder.header(header::CONTENT_TYPE, content_type);
        builder = builder.header(header::ACCEPT_RANGES, "bytes");
        builder = builder.header(header::CACHE_CONTROL, "private, max-age=86400");

        for hdr in [header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ETAG] {
            if let Some(val) = upstream.headers().get(&hdr) {
                builder = builder.header(hdr, val);
            }
        }

        let body = Body::from_stream(upstream.bytes_stream());
        builder
            .body(body)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("response build failed: {e}")))
    }

    async fn delete_object(&self, object_key: &str) -> Result<(), AppError> {
        let token = self.access_token().await?;
        let url = format!("{}/{object_key}", self.files_url());
        let resp = self
            .http
            .delete(url)
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| AppError::Storage(format!("Drive delete failed: {e}")))?;

        if !resp.status().is_success() && resp.status() != reqwest::StatusCode::NOT_FOUND {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive delete HTTP {status}: {body}"
            )));
        }
        Ok(())
    }
}

/// Interactive helper URL builder for `omohide-server gdrive-auth`.
pub fn build_gdrive_consent_url(client_id: &str, redirect_uri: &str) -> String {
    format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent",
        urlencoding::encode(client_id),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(GDRIVE_SCOPE),
    )
}

pub async fn exchange_gdrive_auth_code(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
) -> anyhow::Result<serde_json::Value> {
    let form = [
        ("code", code),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
    ];
    let resp = http.post(GOOGLE_TOKEN_URL).form(&form).send().await?;
    let status = resp.status();
    let json: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        anyhow::bail!("Google OAuth token exchange failed ({status}): {json}");
    }
    Ok(json)
}
