use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration as StdDuration, Instant},
};

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use chrono::{Duration, Utc};
use futures_util::{StreamExt, TryStreamExt};
use md5::{Digest, Md5};
use serde::Deserialize;
use sqlx::SqlitePool;
use tokio::sync::{Mutex, Notify};

use crate::{
    backup::BackupStore,
    config::{GDriveConfig, StorageBackendKind},
    encryption::{Keyring, pieces},
    error::AppError,
    metrics::{SendTo, Service},
};

use super::{
    ConversionTrouble, DirectReads, DirectUploads, FileEncryption, Quota, StorageCheck,
    StorageProvider, UploadHint, UploadTarget,
    gdrive_album::Folder,
    gdrive_convert::{Family, converted_name},
    gdrive_direct::Sessions,
    gdrive_encryption::SEALED_MIME,
    gdrive_viewer::Viewer,
};

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_API_URL: &str = "https://www.googleapis.com";
pub(super) const METADATA_TIMEOUT: StdDuration = StdDuration::from_secs(30);

pub(super) const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
pub(super) const SHORTCUT_MIME: &str = "application/vnd.google-apps.shortcut";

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
struct GeneratedIds {
    ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct DriveMetadata {
    pub name: String,
    /// Empty when the file is in a folder that this app may not see.
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub trashed: bool,
    /// In bytes. Drive writes it as text.
    pub size: Option<String>,
    #[serde(default, rename = "mimeType")]
    pub mime_type: String,
    #[serde(rename = "md5Checksum")]
    pub md5: Option<String>,
}

/// A file about to be uploaded.
pub(super) struct NewFile<'a> {
    pub metadata: serde_json::Value,
    pub mime_type: &'a str,
    pub size: Option<u64>,
    /// The site whose pages send the bytes, when this server does not. Drive then answers those
    /// pages, and only those.
    pub browser_origin: Option<&'a str>,
}

pub struct GDriveStorage {
    pub(super) cfg: GDriveConfig,
    pub(super) db: SqlitePool,
    pub(super) http: reqwest::Client,
    pub(super) token_url: String,
    api_url: String,
    token_cache: Arc<Mutex<Option<CachedToken>>>,
    pub(super) folder_lock: Mutex<()>,
    pub(super) sync_lock: Mutex<()>,
    /// Files found gone or in the trash since the start, so they are not looked up every time.
    pub(super) left_alone: Mutex<HashSet<String>>,
    pub(super) sessions: Sessions,
    /// The keys that open the files, once `check_keys` ran.
    pub(super) album_keys: std::sync::RwLock<Option<Arc<Keyring>>>,
    pub(super) keys_lock: Mutex<()>,
    /// Since the start, the album's keys were found or put in order.
    pub(super) keys_settled: AtomicBool,
    pub(super) family: Family,
    pub(super) conversion_lock: Mutex<()>,
    pub(super) conversion_wake: Notify,
    pub(super) conversion_trouble: Mutex<Option<ConversionTrouble>>,
    pub(super) check_lock: Mutex<()>,
    /// A check was started, or the running one stopped.
    pub(super) check_wake: Notify,
    /// The check waits because Drive does not answer.
    pub(super) check_waits: AtomicBool,
    pub(super) last_quota: Mutex<Option<(Instant, Quota)>>,
    /// None: devices do not load from Drive themselves.
    pub(super) viewer: Option<Viewer>,
    pub(super) sharing_lock: Mutex<()>,
    pub(super) sharing_paused: Mutex<Option<Instant>>,
}

impl GDriveStorage {
    pub fn new(cfg: GDriveConfig, http: reqwest::Client, db: SqlitePool) -> Self {
        Self {
            viewer: cfg.viewer_key.clone().map(Viewer::new),
            sharing_lock: Mutex::default(),
            sharing_paused: Mutex::default(),
            cfg,
            db,
            http,
            token_url: GOOGLE_TOKEN_URL.to_string(),
            api_url: GOOGLE_API_URL.to_string(),
            token_cache: Arc::new(Mutex::new(None)),
            folder_lock: Mutex::default(),
            sync_lock: Mutex::default(),
            left_alone: Mutex::default(),
            sessions: Sessions::default(),
            album_keys: Default::default(),
            keys_lock: Mutex::default(),
            keys_settled: AtomicBool::default(),
            family: Family::default(),
            conversion_lock: Mutex::default(),
            conversion_wake: Notify::new(),
            conversion_trouble: Mutex::default(),
            check_lock: Mutex::default(),
            check_wake: Notify::new(),
            check_waits: AtomicBool::default(),
            last_quota: Mutex::default(),
        }
    }

    /// Points the client at a fake Google API.
    #[cfg(test)]
    pub fn with_base_url(mut self, base: &str) -> Self {
        self.token_url = format!("{base}/token");
        self.api_url = base.to_string();
        self
    }

    pub(super) fn files_url(&self) -> String {
        format!("{}/drive/v3/files", self.api_url)
    }

    pub(super) fn about_url(&self) -> String {
        format!("{}/drive/v3/about", self.api_url)
    }

    fn upload_url(&self) -> String {
        format!(
            "{}/upload/drive/v3/files?uploadType=resumable",
            self.api_url
        )
    }

    pub(super) async fn access_token(&self) -> Result<String, AppError> {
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
            .timeout(METADATA_TIMEOUT)
            .send_to(Service::Google)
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

    /// Sends a metadata request and returns the answer, or None for a 404.
    pub(super) async fn request(
        &self,
        what: &str,
        req: reqwest::RequestBuilder,
    ) -> Result<Option<reqwest::Response>, AppError> {
        let token = self.access_token().await?;
        let resp = req
            .bearer_auth(&token)
            .timeout(METADATA_TIMEOUT)
            .send_to(Service::Google)
            .await
            .map_err(|e| AppError::Storage(format!("Drive {what} failed: {e}")))?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive {what} HTTP {status}: {body}"
            )));
        }
        Ok(Some(resp))
    }

    /// An id for something that is about to be made. `kind` is "files" (also folders) or
    /// "shortcuts".
    pub(super) async fn new_id(&self, kind: &str) -> Result<String, AppError> {
        let req = self
            .http
            .get(format!("{}/generateIds", self.files_url()))
            .query(&[("count", "1"), ("space", "drive"), ("type", kind)]);
        let missing = || AppError::Storage("Drive gave no id".into());
        let ids: GeneratedIds = self
            .request("id request", req)
            .await?
            .ok_or_else(missing)?
            .json()
            .await
            .map_err(|e| AppError::Storage(format!("Invalid Drive id response: {e}")))?;
        ids.ids.into_iter().next().ok_or_else(missing)
    }

    /// Makes a folder or a shortcut.
    pub(super) async fn create(&self, metadata: serde_json::Value) -> Result<(), AppError> {
        let req = self
            .http
            .post(self.files_url())
            .query(&[("fields", "id")])
            .json(&metadata);
        self.request("create", req)
            .await?
            .ok_or_else(|| AppError::Storage("Drive create: the parent folder is gone".into()))?;
        Ok(())
    }

    /// None when there is no such file, or none that this app may see.
    pub(super) async fn metadata(&self, id: &str) -> Result<Option<DriveMetadata>, AppError> {
        let req = self
            .http
            .get(format!("{}/{id}", self.files_url()))
            .query(&[("fields", "name,parents,trashed,size,mimeType,md5Checksum")]);
        match self.request("lookup", req).await? {
            Some(resp) => resp
                .json()
                .await
                .map(Some)
                .map_err(|e| AppError::Storage(format!("Invalid Drive lookup response: {e}"))),
            None => Ok(None),
        }
    }

    /// Moves a file (to the first, from the second) and/or renames it.
    pub(super) async fn update_file(
        &self,
        id: &str,
        parents: Option<(&str, &[String])>,
        name: Option<&str>,
    ) -> Result<(), AppError> {
        let mut query = vec![("fields", "id".to_string())];
        if let Some((to, from)) = parents {
            query.push(("addParents", to.to_string()));
            if !from.is_empty() {
                query.push(("removeParents", from.join(",")));
            }
        }
        let body = match name {
            Some(name) => serde_json::json!({ "name": name }),
            None => serde_json::json!({}),
        };
        let req = self
            .http
            .patch(format!("{}/{id}", self.files_url()))
            .query(&query)
            .json(&body);
        self.request("update", req)
            .await?
            .ok_or_else(|| AppError::Storage("Drive update: the file is gone".into()))?;
        Ok(())
    }

    /// Moves a file to Drive's trash. Its owner can get it back there for 30 days.
    pub(super) async fn trash_file(&self, id: &str) -> Result<(), AppError> {
        let req = self
            .http
            .patch(format!("{}/{id}", self.files_url()))
            .query(&[("fields", "id")])
            .json(&serde_json::json!({ "trashed": true }));
        // None: it is not there, so there is nothing to do.
        self.request("move to the trash", req).await?;
        Ok(())
    }

    /// The Drive id for an upload, and whether it was given out before.
    pub(super) async fn id_for_upload(&self, object_key: &str) -> Result<(String, bool), AppError> {
        let known: Option<String> =
            sqlx::query_scalar("SELECT drive_id FROM drive_uploads WHERE object_key = ?")
                .bind(object_key)
                .fetch_optional(&self.db)
                .await?;
        if let Some(id) = known {
            return Ok((id, true));
        }
        let id = self.new_id("files").await?;
        sqlx::query("INSERT INTO drive_uploads (object_key, drive_id) VALUES (?, ?)")
            .bind(object_key)
            .bind(&id)
            .execute(&self.db)
            .await?;
        Ok((id, false))
    }

    /// Opens a resumable upload and returns its address, which works without a token.
    pub(super) async fn open_session(&self, file: &NewFile<'_>) -> Result<String, AppError> {
        let token = self.access_token().await?;
        let mut req = self
            .http
            .post(self.upload_url())
            .bearer_auth(&token)
            .timeout(METADATA_TIMEOUT)
            .header("X-Upload-Content-Type", file.mime_type);
        if let Some(size) = file.size {
            req = req.header("X-Upload-Content-Length", size);
        }
        if let Some(origin) = file.browser_origin {
            req = req.header(header::ORIGIN, origin);
        }
        let resp = req
            .json(&file.metadata)
            .send_to(Service::Google)
            .await
            .map_err(|e| AppError::Storage(format!("Drive resumable init failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "Drive resumable init HTTP {status}: {body}"
            )));
        }

        resp.headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| {
                AppError::Storage("Drive did not return resumable Location header".into())
            })
    }

    /// Streams a new file to Drive and returns its id.
    pub(super) async fn upload(
        &self,
        metadata: serde_json::Value,
        mime_type: &str,
        body: impl Into<reqwest::Body>,
        content_length: Option<u64>,
    ) -> Result<String, AppError> {
        let session_uri = self
            .open_session(&NewFile {
                metadata,
                mime_type,
                size: content_length,
                browser_origin: None,
            })
            .await?;

        let mut put_req = self
            .http
            .put(session_uri)
            .header(header::CONTENT_TYPE, mime_type);
        if let Some(len) = content_length {
            put_req = put_req.header(header::CONTENT_LENGTH, len);
        }
        let put_resp = put_req
            .body(body)
            .send_file_to(Service::Google)
            .await
            .map_err(|e| {
                // The address would let anyone who reads the log send the file.
                let e = e.without_url();
                AppError::Storage(format!("Drive resumable upload failed: {e}"))
            })?;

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

    pub(super) async fn delete_file(&self, id: &str) -> Result<(), AppError> {
        let req = self.http.delete(format!("{}/{id}", self.files_url()));
        self.request("delete", req).await?;
        Ok(())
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
        // Already a Drive id: this upload arrived before.
        if !hint.object_key.contains('/') {
            discard(body).await;
            return Ok(hint.object_key.clone());
        }
        // The same id every time, so sending an upload again cannot store it twice.
        let (id, sent_before) = self.id_for_upload(&hint.object_key).await?;
        let folder = Folder::for_upload(hint.is_thumb);
        // What this upload was given before counts, also when the setting changed since.
        let known = self.encrypted_file(&id).await?;
        if sent_before && self.metadata(&id).await?.is_some() {
            discard(body).await;
            if let Some(file) = known {
                self.encrypted_size(&id, &file).await?;
            }
            self.remember_filed(&id, &folder.key(), None).await?;
            return Ok(id);
        }
        let seal = match known {
            // The same key must never encrypt another file.
            Some(file)
                if file.size.is_some() && content_length.is_some_and(|n| Some(n) != file.size) =>
            {
                return Err(AppError::BadRequest(
                    "This is not the announced file".into(),
                ));
            }
            Some(file) => Some(file.seal),
            None if self.encrypts_new_files().await? => Some(
                self.new_encrypted_file(&id, &hint.mime_type, content_length)
                    .await?,
            ),
            None => None,
        };
        let parent_id = self.folder(&folder, &mut HashMap::new()).await?;
        let filename = hint.object_key.rsplit('/').next().unwrap_or_default();
        let metadata = serde_json::json!({
            "id": id,
            "name": converted_name(filename, seal.is_some()),
            "parents": [parent_id],
        });
        let family = self.family.clone();
        let body = body
            .into_data_stream()
            .inspect(move |_| family.is_waiting());
        let id = match &seal {
            Some(seal) => {
                let size = content_length.map(|n| seal.stored_size(n));
                // To tell later that nothing was lost. The page may know it from the phone.
                let md5 = Arc::new(std::sync::Mutex::new(Md5::new()));
                let seen = md5.clone();
                let body = body.inspect_ok(move |part| {
                    seen.lock().expect("never poisoned").update(part);
                });
                let body = reqwest::Body::wrap_stream(pieces::seal(seal, body));
                let id = self.upload(metadata, SEALED_MIME, body, size).await?;
                if let Some(file) = self.encrypted_file(&id).await? {
                    self.encrypted_size(&id, &file).await?;
                }
                let md5 = md5.lock().expect("never poisoned").clone().finalize();
                self.remember_content_md5(&id, &hex::encode(md5)).await?;
                id
            }
            None => {
                let body = reqwest::Body::wrap_stream(body);
                self.upload(metadata, &hint.mime_type, body, content_length)
                    .await?
            }
        };

        self.remember_filed(&id, &folder.key(), None).await?;
        Ok(id)
    }

    async fn read_object_response(
        &self,
        object_key: &str,
        mime_type: &str,
        range_header: Option<&str>,
        save_as: Option<&str>,
    ) -> Result<Response, AppError> {
        self.family.is_waiting();
        if let Some(file) = self.encrypted_file(object_key).await? {
            return self
                .encrypted_response(object_key, file, range_header, save_as)
                .await;
        }
        let token = self.access_token().await?;
        let url = format!("{}/{object_key}?alt=media", self.files_url());

        let mut req = self.http.get(url).bearer_auth(&token);
        if let Some(range) = range_header {
            req = req.header(header::RANGE, range);
        }

        let upstream = req
            .send_to(Service::Google)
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

        if let Some(name) = save_as {
            builder = builder.header(header::CONTENT_DISPOSITION, super::attachment(name));
        }

        for hdr in [header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ETAG] {
            if let Some(val) = upstream.headers().get(&hdr) {
                builder = builder.header(hdr, val);
            }
        }

        let family = self.family.clone();
        let body = upstream
            .bytes_stream()
            .inspect(move |_| family.is_waiting());
        let body = Body::from_stream(body);
        builder
            .body(body)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("response build failed: {e}")))
    }

    /// What Drive refuses to delete now is tried again by `sync_album`.
    async fn delete_object(&self, object_key: &str) -> Result<(), AppError> {
        // Not a Drive id: the upload was reserved but never arrived.
        if object_key.contains('/') {
            return Ok(());
        }
        let deleted = self.delete_file(object_key).await;
        let sql: &[&str] = match deleted {
            Ok(()) => &[
                "DELETE FROM drive_files WHERE drive_id = ?",
                "DELETE FROM drive_encrypted_files WHERE drive_id = ?",
                "DELETE FROM drive_pending_deletes WHERE drive_id = ?",
            ],
            Err(_) => &["INSERT OR IGNORE INTO drive_pending_deletes (drive_id) VALUES (?)"],
        };
        for sql in sql {
            sqlx::query(sql).bind(object_key).execute(&self.db).await?;
        }
        deleted
    }

    async fn stored_md5(&self, object_key: &str) -> Result<Option<String>, AppError> {
        // Not a Drive id: the upload was reserved but never arrived.
        if object_key.contains('/') {
            return Ok(None);
        }
        if let Some(file) = self.encrypted_file(object_key).await? {
            return Ok(file.md5);
        }
        let file = self.metadata(object_key).await?;
        Ok(file.filter(|f| !f.trashed).and_then(|f| f.md5))
    }

    async fn sync_album(&self) -> Result<(), AppError> {
        self.sync().await?;
        self.clear_abandoned_uploads().await
    }

    fn direct_uploads(&self) -> Option<&dyn DirectUploads> {
        Some(self)
    }

    fn direct_reads(&self) -> Option<&dyn DirectReads> {
        self.viewer.is_some().then_some(self as _)
    }

    fn backup_store(&self) -> Option<&dyn BackupStore> {
        Some(self)
    }

    fn encryption(&self) -> Option<&dyn FileEncryption> {
        self.cfg.encryption_keys.is_some().then_some(self as _)
    }

    async fn check(&self) -> Option<StorageCheck> {
        Some(self.check_drive().await)
    }

    async fn quota(&self) -> Result<Option<Quota>, AppError> {
        self.recent_quota().await.map(Some)
    }
}

/// Reads a body to its end, so that the browser gets the answer and not a closed connection.
async fn discard(body: Body) {
    let mut chunks = body.into_data_stream();
    while let Some(Ok(_)) = chunks.next().await {}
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
