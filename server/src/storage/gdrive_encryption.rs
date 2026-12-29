//! Photos, videos and database copies that Google cannot look into (see `crate::encryption`).
//!
//! What stays visible to Google: how many files there are, their sizes, when they came, their
//! names (the date taken) and the folders, which are named after people. Those stay on purpose:
//! decrypted with nothing but the key, the files are still sorted.
//!
//! Whether a file is encrypted is a property of the file, not of the setting, so both kinds live
//! side by side and the setting can change at any time.

use std::ops::Range;

use anyhow::{Context, bail};
use async_trait::async_trait;
use axum::{
    body::Body,
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt, stream::BoxStream};

use crate::{
    encryption::{Keyring, Seal, pieces::Stretch},
    error::AppError,
};

use super::{EncryptionStatus, FileEncryption, gdrive::GDriveStorage};

/// All that Google learns about the content.
pub(super) const SEALED_MIME: &str = "application/octet-stream";
/// As the `age` tool names them.
pub(super) const SEALED_SUFFIX: &str = ".age";

pub(super) struct EncryptedFile {
    pub seal: Seal,
    pub mime_type: String,
    /// None until it has arrived.
    pub size: Option<u64>,
    /// Of the photo or video itself, to find duplicates.
    pub md5: Option<String>,
}

#[derive(sqlx::FromRow)]
struct EncryptedFileRow {
    header: Vec<u8>,
    mime_type: String,
    size_bytes: Option<i64>,
    md5: Option<String>,
}

#[derive(sqlx::FromRow)]
pub(super) struct Settings {
    pub enabled: bool,
    pub converting: bool,
    recipient: Option<String>,
}

pub(super) fn storage_error(what: &str) -> impl Fn(anyhow::Error) -> AppError {
    move |e| AppError::Storage(format!("{what}: {e:#}"))
}

/// The part of a file that a Range header asks for.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Everything,
    Part(Range<u64>),
    OutsideOfTheFile,
}

/// Anything unusual gets the whole file, as the standard allows.
fn asked(range_header: Option<&str>, size: u64) -> Asked {
    let Some((from, to)) = range_header
        .and_then(|h| h.trim().strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
    else {
        return Asked::Everything;
    };
    let number = |text: &str| text.trim().parse::<u64>().ok();
    match (number(from), number(to)) {
        (Some(from), _) if from >= size => Asked::OutsideOfTheFile,
        (Some(from), Some(to)) if to >= from => Asked::Part(from..size.min(to.saturating_add(1))),
        (Some(from), None) if to.trim().is_empty() => Asked::Part(from..size),
        (None, Some(0)) if from.trim().is_empty() => Asked::OutsideOfTheFile,
        (None, Some(last)) if from.trim().is_empty() && size > 0 => {
            Asked::Part(size.saturating_sub(last)..size)
        }
        _ => Asked::Everything,
    }
}

impl GDriveStorage {
    pub(super) fn keys(&self) -> Result<&Keyring, AppError> {
        self.cfg.encryption_keys.as_deref().ok_or_else(|| {
            AppError::Storage("the file is encrypted, and DRIVE_ENCRYPTION_KEY is not set".into())
        })
    }

    pub(super) async fn settings(&self) -> Result<Settings, AppError> {
        Ok(
            sqlx::query_as("SELECT enabled, converting, recipient FROM drive_encryption")
                .fetch_one(&self.db)
                .await?,
        )
    }

    pub(super) async fn encrypts_new_files(&self) -> Result<bool, AppError> {
        Ok(self.settings().await?.enabled)
    }

    /// Refuses to start with a key that does not fit the files, before anything is written with
    /// it or a photo fails to open.
    pub async fn check_keys(&self) -> anyhow::Result<()> {
        let settings = self.settings().await?;
        let mut needed: Vec<(String, i64)> = sqlx::query_as(
            "SELECT recipient, COUNT(*) FROM drive_encrypted_files GROUP BY recipient",
        )
        .fetch_all(&self.db)
        .await?;
        if settings.enabled
            && let Some(recipient) = &settings.recipient
            && !needed.iter().any(|(r, _)| r == recipient)
        {
            needed.push((recipient.clone(), 0));
        }
        let keys = self.cfg.encryption_keys.as_deref();
        for (recipient, files) in needed {
            if keys.is_some_and(|k| k.has(&recipient)) {
                continue;
            }
            let problem = match keys {
                None => "is not set".to_string(),
                Some(k) => format!("holds another key ({})", k.current()),
            };
            bail!(
                "DRIVE_ENCRYPTION_KEY {problem}, but the album uses the key {recipient}, and \
                 {files} files in Google Drive open only with it. Put that key back from your \
                 copy. To change to a new key, put the new one in the first line and leave the \
                 old one below it. Nothing was changed. See \"Encryption\" in the README."
            );
        }
        if let Some(keys) = keys
            && settings.enabled
            && settings.recipient.as_deref() != Some(keys.current())
        {
            tracing::info!(
                key = keys.current(),
                "new files are encrypted with a new key"
            );
            sqlx::query("UPDATE drive_encryption SET recipient = ?")
                .bind(keys.current())
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }

    /// None: the file is stored as it is.
    pub(super) async fn encrypted_file(&self, id: &str) -> Result<Option<EncryptedFile>, AppError> {
        let row: Option<EncryptedFileRow> = sqlx::query_as(
            "SELECT header, mime_type, size_bytes, md5 FROM drive_encrypted_files
             WHERE drive_id = ?",
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let seal = self
            .keys()?
            .open(&row.header)
            .map_err(storage_error("open an encrypted file"))?;
        Ok(Some(EncryptedFile {
            seal,
            mime_type: row.mime_type,
            size: row.size_bytes.map(|s| s as u64),
            md5: row.md5,
        }))
    }

    pub(super) async fn remember_content_md5(&self, id: &str, md5: &str) -> Result<(), AppError> {
        sqlx::query("UPDATE drive_encrypted_files SET md5 = ? WHERE drive_id = ?")
            .bind(md5)
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Gives a file that is about to be stored its own key. Written down first, so that a file is
    /// never in Drive without the server knowing that it is encrypted.
    pub(super) async fn new_encrypted_file(
        &self,
        id: &str,
        mime_type: &str,
        size: Option<u64>,
    ) -> Result<Seal, AppError> {
        let keys = self.keys()?;
        let seal = keys
            .seal()
            .map_err(storage_error("make a key for a file"))?;
        sqlx::query(
            "INSERT INTO drive_encrypted_files (drive_id, header, recipient, mime_type, size_bytes)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&seal.header)
        .bind(keys.current())
        .bind(mime_type)
        .bind(size.map(|s| s as i64))
        .execute(&self.db)
        .await?;
        Ok(seal)
    }

    /// The size of the photo or video itself. Asks Drive when the browser never said.
    pub(super) async fn encrypted_size(
        &self,
        id: &str,
        file: &EncryptedFile,
    ) -> Result<u64, AppError> {
        if let Some(size) = file.size {
            return Ok(size);
        }
        let stored = self.metadata(id).await?.and_then(|m| m.size);
        let size = stored
            .and_then(|s| s.parse::<u64>().ok())
            .and_then(|s| s.checked_sub(file.seal.header.len() as u64))
            .and_then(crate::encryption::pieces::plain_len)
            .ok_or_else(|| AppError::Storage("an encrypted file did not arrive whole".into()))?;
        sqlx::query("UPDATE drive_encrypted_files SET size_bytes = ? WHERE drive_id = ?")
            .bind(size as i64)
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(size)
    }

    /// Part of a file as it is in Drive.
    pub(super) async fn stored_bytes(
        &self,
        id: &str,
        range: Range<u64>,
    ) -> Result<BoxStream<'static, reqwest::Result<Bytes>>, AppError> {
        let failed = |e: String| AppError::Storage(format!("Drive download failed: {e}"));
        let resp = self
            .http
            .get(format!("{}/{id}?alt=media", self.files_url()))
            .bearer_auth(self.access_token().await?)
            .header(
                header::RANGE,
                format!("bytes={}-{}", range.start, range.end.saturating_sub(1)),
            )
            .send()
            .await
            .map_err(|e| failed(e.to_string()))?;
        if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(failed(format!("HTTP {}", resp.status())));
        }
        Ok(resp.bytes_stream().boxed())
    }

    /// Part of the photo or video in an encrypted file. `size` is that of the photo or video.
    pub(super) async fn opened_bytes(
        &self,
        id: &str,
        seal: &Seal,
        range: Range<u64>,
        size: u64,
    ) -> Result<impl Stream<Item = std::io::Result<Bytes>> + Send + use<>, AppError> {
        let stretch = Stretch::new(range, size);
        let start = seal.header.len() as u64;
        let sealed = stretch.sealed();
        let stored = self
            .stored_bytes(id, start + sealed.start..start + sealed.end)
            .await?;
        Ok(stretch.open(&seal.key, stored))
    }

    /// Answers a browser like Drive does for a file that is not encrypted.
    pub(super) async fn encrypted_response(
        &self,
        id: &str,
        file: EncryptedFile,
        range_header: Option<&str>,
        save_as: Option<&str>,
    ) -> Result<Response, AppError> {
        let size = self.encrypted_size(id, &file).await?;
        let mut builder = Response::builder().header(header::ACCEPT_RANGES, "bytes");
        let range = match asked(range_header, size) {
            Asked::Everything => 0..size,
            Asked::Part(range) => {
                builder = builder.status(StatusCode::PARTIAL_CONTENT).header(
                    header::CONTENT_RANGE,
                    format!("bytes {}-{}/{size}", range.start, range.end - 1),
                );
                range
            }
            Asked::OutsideOfTheFile => {
                return builder
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{size}"))
                    .body(Body::empty())
                    .map_err(|e| AppError::Internal(e.into()));
            }
        };
        if let Some(name) = save_as {
            builder = builder.header(header::CONTENT_DISPOSITION, super::attachment(name));
        }
        let content_type = HeaderValue::from_str(&file.mime_type)
            .unwrap_or_else(|_| HeaderValue::from_static(SEALED_MIME));
        let length = range.end - range.start;
        let id_for_log = id.to_string();
        let content = self
            .opened_bytes(id, &file.seal, range, size)
            .await?
            .inspect(move |part| {
                if let Err(e) = part {
                    tracing::error!(error = %e, drive_id = id_for_log, "could not open a file");
                }
            });
        builder
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CONTENT_LENGTH, length)
            .header(header::CACHE_CONTROL, "private, max-age=86400")
            .body(Body::from_stream(content))
            .map_err(|e| AppError::Internal(e.into()))
    }

    /// Whether a file that a browser encrypted and sent is the announced one: it has the right
    /// size, begins with the header that the server made, and its first and last piece open.
    pub(super) async fn arrived_encrypted(
        &self,
        id: &str,
        file: &EncryptedFile,
        stored_size: Option<&str>,
    ) -> Result<bool, AppError> {
        let size = file.size.unwrap_or_default();
        let seal = &file.seal;
        if stored_size != Some(seal.stored_size(size).to_string().as_str()) {
            return Ok(false);
        }
        let mut begin = self.stored_bytes(id, 0..seal.header.len() as u64).await?;
        let mut header = Vec::new();
        while let Some(part) = begin.next().await {
            let part = part.map_err(|e| AppError::Storage(format!("Drive download: {e}")))?;
            header.extend_from_slice(&part);
        }
        if header != seal.header {
            return Ok(false);
        }
        for range in [0..size.min(1), size.saturating_sub(1)..size] {
            let mut pieces = Box::pin(self.opened_bytes(id, seal, range, size).await?);
            while let Some(piece) = pieces.next().await {
                match piece {
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::InvalidData => return Ok(false),
                    Err(e) => return Err(AppError::Storage(format!("Drive download: {e}"))),
                }
            }
        }
        Ok(true)
    }

    /// Forgets the key of a file that was deleted.
    pub(super) async fn forget_encrypted_file(&self, id: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM drive_encrypted_files WHERE drive_id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    async fn status_now(&self) -> anyhow::Result<EncryptionStatus> {
        let settings = self.settings().await?;
        let (total, encrypted): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COUNT(e.drive_id) FROM moments m
             LEFT JOIN drive_encrypted_files e ON e.drive_id = m.object_key
             WHERE m.storage_backend = 'gdrive'",
        )
        .fetch_one(&self.db)
        .await
        .context("count the encrypted files")?;
        Ok(EncryptionStatus {
            enabled: settings.enabled,
            converting: settings.converting,
            key: self.keys()?.current().to_string(),
            total,
            encrypted,
            left: self.moments_to_convert(settings.enabled).await?,
            trouble: *self.conversion_trouble.lock().await,
        })
    }
}

#[async_trait]
impl FileEncryption for GDriveStorage {
    async fn encrypts_new_files(&self) -> Result<bool, AppError> {
        self.encrypts_new_files().await
    }

    async fn status(&self) -> Result<EncryptionStatus, AppError> {
        self.status_now().await.map_err(AppError::Internal)
    }

    async fn set_enabled(&self, enabled: bool) -> Result<(), AppError> {
        // Files from before change only when an owner asks for it, whichever way it goes.
        sqlx::query(
            "UPDATE drive_encryption
             SET enabled = ?1, converting = 0, recipient = CASE WHEN ?1 THEN ?2 ELSE recipient END",
        )
        .bind(enabled)
        .bind(self.keys()?.current())
        .execute(&self.db)
        .await?;
        Ok(())
    }

    async fn set_converting(&self, converting: bool) -> Result<(), AppError> {
        sqlx::query("UPDATE drive_encryption SET converting = ?")
            .bind(converting)
            .execute(&self.db)
            .await?;
        *self.conversion_trouble.lock().await = None;
        self.conversion_wake.notify_one();
        Ok(())
    }

    async fn remember_md5(&self, object_key: &str, md5: &str) -> Result<(), AppError> {
        self.remember_content_md5(object_key, md5).await
    }

    async fn convert(&self) -> Result<(), AppError> {
        self.convert_files().await
    }

    async fn work_to_do(&self) {
        self.conversion_wake.notified().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read_as_browsers_write_them() {
        for (header, expected) in [
            ("bytes=0-", Asked::Part(0..100)),
            ("bytes=0-1", Asked::Part(0..2)),
            ("bytes=90-500", Asked::Part(90..100)),
            ("bytes=99-", Asked::Part(99..100)),
            ("bytes=-10", Asked::Part(90..100)),
            ("bytes=-500", Asked::Part(0..100)),
            ("bytes=100-", Asked::OutsideOfTheFile),
            ("bytes=-0", Asked::OutsideOfTheFile),
            ("bytes=5-2", Asked::Everything),
            ("bytes=0-1,5-6", Asked::Everything),
            ("bytes=a-b", Asked::Everything),
            ("seconds=1-2", Asked::Everything),
        ] {
            assert_eq!(asked(Some(header), 100), expected, "{header}");
        }
        assert_eq!(asked(None, 100), Asked::Everything);
        assert_eq!(asked(Some("bytes=0-"), 0), Asked::OutsideOfTheFile);
        assert_eq!(asked(Some("bytes=-5"), 0), Asked::Everything);
    }
}
