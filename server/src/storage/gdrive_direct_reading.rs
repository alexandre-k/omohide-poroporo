//! Encrypted photos and videos that a family device loads from Drive itself and opens itself, so
//! that they do not pass through this server.
//!
//! Drive has no address that opens one private file for a short time. What it has is a token, and
//! that opens everything its account can see. So the token is that of an account that can see
//! nothing but single encrypted files (`gdrive_viewer`): with the token alone, nobody sees a
//! photo. The key of a file comes from this server, for one post at a time, after the login was
//! checked.
//!
//! - A file is shared with that account when someone first looks at it, after a look at what is in
//!   it. That first time it still goes through the server.
//! - No folder is ever shared, nor a file that is not encrypted. The database copies, the album's
//!   keys, previews and files not posted yet stay out of reach.
//! - No token is given out unless every photo and video is encrypted.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::http::header;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;

use crate::{
    error::AppError,
    metrics::{SendTo, Service},
};

use super::{
    DirectFile, DirectRead, DirectReads,
    gdrive::{GDriveStorage, METADATA_TIMEOUT},
    gdrive_viewer::Viewer,
};

/// After Google refused to share a file. Until then, files go through the server.
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// It only allows so many shares a day.
const LONG_PAUSE: Duration = Duration::from_secs(6 * 3600);

impl GDriveStorage {
    async fn is_viewable(&self, id: &str, viewer: &Viewer) -> Result<bool, AppError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM drive_viewable_files WHERE drive_id = ? AND viewer = ?)",
        )
        .bind(id)
        .bind(&viewer.key.email)
        .fetch_one(&self.db)
        .await?)
    }

    /// Lets the view-only account see one encrypted file.
    async fn share(&self, id: &str, viewer: &Viewer) -> Result<(), AppError> {
        // By what is in Drive now, and not only by what the album knows about it.
        let stored = self.metadata(id).await?.filter(|file| !file.trashed);
        let is_encrypted = match (self.encrypted_file(id).await?, stored) {
            (Some(file), Some(stored)) => {
                self.arrived_encrypted(id, &file, stored.size.as_deref())
                    .await?
            }
            _ => false,
        };
        if !is_encrypted {
            return Err(AppError::Storage(
                "a file in Drive is not the encrypted one that the album put there".into(),
            ));
        }
        let resp = self
            .http
            .post(format!("{}/{id}/permissions", self.files_url()))
            .query(&[("sendNotificationEmail", "false"), ("fields", "id")])
            .bearer_auth(self.access_token().await?)
            .timeout(METADATA_TIMEOUT)
            .json(&json!({ "type": "user", "role": "reader", "emailAddress": viewer.key.email }))
            .send_to(Service::Google)
            .await
            .map_err(|e| AppError::Storage(format!("Drive share failed: {e}")))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let pause = match body.contains("sharingRateLimitExceeded") {
                true => LONG_PAUSE,
                false => PAUSE,
            };
            *self.sharing_paused.lock().await = Some(Instant::now() + pause);
            return Err(AppError::Storage(format!(
                "Drive share HTTP {status}: {body}"
            )));
        }
        sqlx::query(
            // Unless it was deleted meanwhile.
            "INSERT OR IGNORE INTO drive_viewable_files (drive_id, viewer)
             SELECT drive_id, ? FROM drive_encrypted_files WHERE drive_id = ?",
        )
        .bind(&viewer.key.email)
        .bind(id)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    fn viewer(&self) -> Result<&Viewer, AppError> {
        self.viewer
            .as_ref()
            .ok_or_else(|| AppError::BadRequest("GDRIVE_VIEWER_KEY is not set".into()))
    }
}

#[async_trait]
impl DirectReads for GDriveStorage {
    async fn is_ready(&self) -> Result<bool, AppError> {
        let settings = self.settings().await?;
        Ok(settings.enabled
            && !settings.converting
            && self.cfg.encryption_keys.is_some()
            && self.moments_to_convert(true).await? == 0)
    }

    async fn open(&self, object_key: &str) -> Result<DirectRead, AppError> {
        let viewer = self.viewer()?;
        if !self.is_ready().await? {
            return Ok(DirectRead::No);
        }
        let Some(file) = self.encrypted_file(object_key).await? else {
            return Ok(DirectRead::No);
        };
        let Some(size) = file.size.filter(|size| *size > 0) else {
            return Ok(DirectRead::No);
        };
        if !self.is_viewable(object_key, viewer).await? {
            return Ok(DirectRead::NotYet);
        }
        let token = viewer.token(&self.http, &self.token_url).await?;
        Ok(DirectRead::Yes(DirectFile {
            url: format!("{}/{object_key}?alt=media", self.files_url()),
            expires_in: token.expires_in(),
            token: token.token,
            start: file.seal.header.len() as u64,
            key: STANDARD.encode(file.seal.key.0),
            size,
            mime_type: file.mime_type,
        }))
    }

    async fn make_viewable(&self, object_key: &str) -> Result<(), AppError> {
        // Someone who opens a video asks many times. One request to Google at a time is enough.
        let Ok(_one_at_a_time) = self.sharing_lock.try_lock() else {
            return Ok(());
        };
        let paused = *self.sharing_paused.lock().await;
        let viewer = self.viewer()?;
        if paused.is_some_and(|until| Instant::now() < until)
            || self.is_viewable(object_key, viewer).await?
        {
            return Ok(());
        }
        self.share(object_key, viewer).await
    }

    async fn try_out(&self) -> Result<(), AppError> {
        let viewer = self.viewer()?;
        let token = viewer.token(&self.http, &self.token_url).await?;
        let newest: Option<String> = sqlx::query_scalar(
            "SELECT m.object_key FROM moments m
             JOIN drive_encrypted_files e ON e.drive_id = m.object_key
             WHERE e.size_bytes > 0 ORDER BY m.created_at DESC LIMIT 1",
        )
        .fetch_optional(&self.db)
        .await?;
        let Some(id) = newest else {
            return Ok(());
        };
        if !self.is_viewable(&id, viewer).await? {
            self.share(&id, viewer).await?;
        }
        let read = self
            .http
            .get(format!("{}/{id}?alt=media", self.files_url()))
            .bearer_auth(&token.token)
            .header(header::RANGE, "bytes=0-0")
            .timeout(METADATA_TIMEOUT)
            .send_to(Service::Google)
            .await
            .map_err(|e| AppError::Storage(format!("Drive download failed: {e}")))?;
        let status = read.status();
        if !status.is_success() {
            let body = read.text().await.unwrap_or_default();
            return Err(AppError::Storage(format!(
                "the view-only Google account cannot read a file: HTTP {status}: {body}"
            )));
        }
        Ok(())
    }
}
