//! Photos and videos that the browser sends straight to Google Drive.
//!
//! The server opens a resumable upload under a Drive id it reserved and hands out the address of
//! that upload. The address is good for this one file and nothing else in the Drive; the Google
//! token stays here. A browser cannot read how far Drive got (Drive's answer does not show it to
//! other sites), so after a broken connection it asks the server, which asks Drive.
//!
//! The addresses are kept in memory only, so they are in no log, database or backup. After a
//! restart a half-sent file starts over under the same id.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{TimeDelta, Utc};
use reqwest::{StatusCode, header};
use serde_json::json;

use crate::{
    error::AppError,
    metrics::{SendTo, Service},
};

use super::{
    DirectState, DirectUpload, DirectUploads,
    gdrive::{GDriveStorage, METADATA_TIMEOUT, NewFile},
    gdrive_album::Folder,
    gdrive_convert::converted_name,
    gdrive_encryption::SEALED_MIME,
};

/// Drive forgets an unfinished upload after a week. What arrived but was never posted goes to
/// the trash then, where Drive keeps it for another 30 days.
const ABANDONED_AFTER: TimeDelta = TimeDelta::days(7);

#[derive(Clone)]
pub(super) struct Session {
    url: String,
    opened_at: i64,
}

/// By object key.
pub(super) type Sessions = tokio::sync::Mutex<HashMap<String, Session>>;

enum Progress {
    Received(u64),
    Complete,
    /// Drive does not know the upload any more.
    Gone,
}

fn abandoned_before() -> i64 {
    (Utc::now() - ABANDONED_AFTER).timestamp()
}

impl GDriveStorage {
    async fn progress(&self, session: &Session, size: u64) -> Result<Progress, AppError> {
        let failed = |e: String| AppError::Storage(format!("Drive upload status failed: {e}"));
        let resp = self
            .http
            .put(&session.url)
            .header(header::CONTENT_RANGE, format!("bytes */{size}"))
            .header(header::CONTENT_LENGTH, 0)
            .timeout(METADATA_TIMEOUT)
            .send_to(Service::Google)
            .await
            .map_err(|e| failed(e.without_url().to_string()))?;
        match resp.status() {
            StatusCode::PERMANENT_REDIRECT => {
                // "bytes=0-42", or nothing when Drive has nothing yet.
                let last = resp
                    .headers()
                    .get(header::RANGE)
                    .and_then(|v| v.to_str().ok()?.rsplit('-').next()?.parse::<u64>().ok());
                Ok(Progress::Received(last.map_or(0, |last| last + 1)))
            }
            status if status.is_success() => Ok(Progress::Complete),
            status if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS => {
                Err(failed(format!("HTTP {status}")))
            }
            _ => Ok(Progress::Gone),
        }
    }

    /// Moves files that were sent but never posted to the trash.
    pub(super) async fn clear_abandoned_uploads(&self) -> Result<(), AppError> {
        let uploads: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, object_key, thumb_object_key FROM uploads
             WHERE backend = 'gdrive' AND status != 'committed' AND created_at < ?",
        )
        .bind(abandoned_before())
        .fetch_all(&self.db)
        .await?;
        for (upload_id, object_key, thumb_key) in uploads {
            for key in [Some(object_key), thumb_key].into_iter().flatten() {
                if let Some(id) = self.drive_id_of(&key).await? {
                    self.trash_unless_posted(&id).await?;
                }
            }
            sqlx::query("DELETE FROM uploads WHERE id = ? AND status != 'committed'")
                .bind(&upload_id)
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }

    /// An object key is a Drive id once the file is known to be there, and a path before that.
    async fn drive_id_of(&self, object_key: &str) -> Result<Option<String>, AppError> {
        if !object_key.contains('/') {
            return Ok(Some(object_key.to_string()));
        }
        Ok(
            sqlx::query_scalar("SELECT drive_id FROM drive_uploads WHERE object_key = ?")
                .bind(object_key)
                .fetch_optional(&self.db)
                .await?,
        )
    }

    async fn arrived(&self, upload: &DirectUpload<'_>, id: String) -> Result<String, AppError> {
        self.remember_filed(&id, &Folder::Unposted.key(), None)
            .await?;
        self.sessions.lock().await.remove(upload.object_key);
        Ok(id)
    }

    async fn trash_unless_posted(&self, id: &str) -> Result<(), AppError> {
        let posted: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM moments
             WHERE object_key = ?1 OR thumb_object_key = ?1 OR screen_object_key = ?1)",
        )
        .bind(id)
        .fetch_one(&self.db)
        .await?;
        if posted {
            return Ok(());
        }
        self.trash_file(id).await?;
        for sql in [
            "DELETE FROM drive_files WHERE drive_id = ?",
            "DELETE FROM drive_uploads WHERE drive_id = ?",
            "DELETE FROM drive_encrypted_files WHERE drive_id = ?",
        ] {
            sqlx::query(sql).bind(id).execute(&self.db).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl DirectUploads for GDriveStorage {
    async fn open(&self, upload: &DirectUpload<'_>) -> Result<DirectState, AppError> {
        self.family.is_uploading(upload.size);
        let (id, given_before) = self.id_for_upload(upload.object_key).await?;
        // Decided once, so that the rest of a half-sent file fits what is there.
        let seal = if given_before {
            self.encrypted_file(&id).await?.map(|file| file.seal)
        } else if self.encrypts_new_files().await? {
            Some(
                self.new_encrypted_file(&id, upload.mime_type, Some(upload.size))
                    .await?,
            )
        } else {
            None
        };
        let size = match &seal {
            Some(seal) => seal.stored_size(upload.size),
            None => upload.size,
        };
        if given_before {
            let session = self.sessions.lock().await.get(upload.object_key).cloned();
            if let Some(session) = session {
                match self.progress(&session, size).await? {
                    Progress::Complete => return Ok(DirectState::Stored),
                    Progress::Received(received) => {
                        return Ok(DirectState::Open {
                            upload_url: session.url,
                            received,
                            seal,
                        });
                    }
                    Progress::Gone => {}
                }
            }
            if self.metadata(&id).await?.is_some() {
                return Ok(DirectState::Stored);
            }
        }

        let folder = self.folder(&Folder::Unposted, &mut HashMap::new()).await?;
        let name = upload.object_key.rsplit('/').next().unwrap_or_default();
        let name = converted_name(name, seal.is_some());
        let url = self
            .open_session(&NewFile {
                metadata: json!({ "id": id, "name": name, "parents": [folder] }),
                mime_type: if seal.is_some() {
                    SEALED_MIME
                } else {
                    upload.mime_type
                },
                size: Some(size),
                browser_origin: Some(upload.browser_origin),
            })
            .await?;
        let session = Session {
            url: url.clone(),
            opened_at: Utc::now().timestamp(),
        };
        let mut sessions = self.sessions.lock().await;
        sessions.retain(|_, s| s.opened_at > abandoned_before());
        sessions.insert(upload.object_key.to_string(), session);
        Ok(DirectState::Open {
            upload_url: url,
            received: 0,
            seal,
        })
    }

    async fn confirm(&self, upload: &DirectUpload<'_>) -> Result<Option<String>, AppError> {
        self.family.is_waiting();
        let Some(id) = self.drive_id_of(upload.object_key).await? else {
            return Ok(None);
        };
        let Some(file) = self.metadata(&id).await?.filter(|m| !m.trashed) else {
            return Ok(None);
        };
        if let Some(encrypted) = self.encrypted_file(&id).await? {
            if !self
                .arrived_encrypted(&id, &encrypted, file.size.as_deref())
                .await?
            {
                tracing::warn!(
                    expected_size = upload.size,
                    stored_size = file.size,
                    "an encrypted file in Drive is not the one that was announced"
                );
                return Ok(None);
            }
            return self.arrived(upload, id).await.map(Some);
        }
        // "image/", "video/": Drive may name the exact type differently than the phone did.
        let kind = upload.mime_type.split_inclusive('/').next().unwrap_or("");
        let right_kind = file.mime_type.starts_with(kind) || kind == "application/";
        if file.size.as_deref() != Some(upload.size.to_string().as_str()) || !right_kind {
            tracing::warn!(
                expected_size = upload.size,
                expected_type = upload.mime_type,
                size = file.size,
                mime_type = file.mime_type,
                "a file in Drive is not the one that was announced"
            );
            return Ok(None);
        }
        self.arrived(upload, id).await.map(Some)
    }
}
