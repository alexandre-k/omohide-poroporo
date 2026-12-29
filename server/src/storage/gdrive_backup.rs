//! Copies of the database in the app's own part of the album folder:
//!
//! ```text
//! おもひでぽろぽろ/アプリ用データ/データベースのバックアップ/omohide-2026-12-29.db
//! ```
//!
//! They hold the family's names, LINE ids and share links, so the folder does not pass on who
//! the album folder is shared with. Only files with this app's own mark are listed or deleted,
//! and no copy's Drive id is ever written to the database, so the app has no way to serve one.

use std::{collections::HashMap, path::Path};

use async_trait::async_trait;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{
    backup::{BackupStore, StoredBackup},
    error::AppError,
};

use super::{gdrive::GDriveStorage, gdrive_album::Folder};

const MIME: &str = "application/vnd.sqlite3";
/// Only this app can see or set it.
const MARK: (&str, &str) = ("omohideKind", "database-backup");
/// Stays on the name until the stored bytes were compared with the original.
const UNCHECKED: &str = ".unchecked";

#[derive(Deserialize)]
struct FileList {
    files: Vec<ListedFile>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct ListedFile {
    id: String,
    name: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FolderAccess {
    inherited_permissions_disabled: bool,
    shared: bool,
}

impl GDriveStorage {
    async fn backup_folder(&self) -> Result<String, AppError> {
        self.folder(&Folder::Backups, &mut HashMap::new()).await
    }

    async fn marked_files(&self, folder: &str) -> Result<Vec<StoredBackup>, AppError> {
        let (key, value) = MARK;
        let q = format!(
            "'{folder}' in parents and trashed = false \
             and appProperties has {{ key='{key}' and value='{value}' }}"
        );
        let mut found = Vec::new();
        let mut page = String::new();
        loop {
            let mut query = vec![
                ("q", q.as_str()),
                ("fields", "nextPageToken,files(id,name)"),
                ("pageSize", "1000"),
            ];
            if !page.is_empty() {
                query.push(("pageToken", page.as_str()));
            }
            let req = self.http.get(self.files_url()).query(&query);
            let list: FileList = self
                .request("backup list", req)
                .await?
                .ok_or_else(|| AppError::Storage("Drive backup list: folder is gone".into()))?
                .json()
                .await
                .map_err(|e| AppError::Storage(format!("Invalid Drive list response: {e}")))?;
            found.extend(list.files.into_iter().map(|f| StoredBackup {
                id: f.id,
                name: f.name,
            }));
            match list.next_page_token {
                Some(next) => page = next,
                None => return Ok(found),
            }
        }
    }

    /// Someone who may open the album folder in Drive must not be able to open the copies.
    async fn close_backup_folder(&self, folder: &str) -> Result<(), AppError> {
        let url = format!("{}/{folder}", self.files_url());
        let fields = [("fields", "inheritedPermissionsDisabled,shared")];
        let read = async |req: reqwest::RequestBuilder| -> Result<FolderAccess, AppError> {
            self.request("backup folder access", req.query(&fields))
                .await?
                .ok_or_else(|| AppError::Storage("Drive backup folder is gone".into()))?
                .json()
                .await
                .map_err(|e| AppError::Storage(format!("Invalid Drive access response: {e}")))
        };
        let now = read(self.http.get(&url)).await?;
        if now.inherited_permissions_disabled {
            return Ok(());
        }
        let limit = json!({ "inheritedPermissionsDisabled": true });
        let problem = match read(self.http.patch(&url).json(&limit)).await {
            Ok(after) if after.inherited_permissions_disabled => return Ok(()),
            Ok(_) => "Drive ignored the request".to_string(),
            Err(e) => e.to_string(),
        };
        if now.shared {
            return Err(AppError::Storage(format!(
                "the backup folder in Drive is shared with others and could not be closed to \
                 them, so nothing was stored in it: {problem}"
            )));
        }
        tracing::warn!(
            problem,
            "could not close the backup folder in Drive to people the album folder is shared \
             with later; it is shared with nobody now"
        );
        Ok(())
    }

    async fn stored_sha256(&self, id: &str) -> Result<Vec<u8>, AppError> {
        let failed = |e: String| AppError::Storage(format!("Drive backup read-back failed: {e}"));
        let resp = self
            .http
            .get(format!("{}/{id}?alt=media", self.files_url()))
            .bearer_auth(self.access_token().await?)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| failed(e.to_string()))?;
        let mut hash = Sha256::new();
        let mut chunks = resp.bytes_stream();
        while let Some(chunk) = chunks.next().await {
            hash.update(chunk.map_err(|e| failed(e.to_string()))?);
        }
        Ok(hash.finalize().to_vec())
    }
}

#[async_trait]
impl BackupStore for GDriveStorage {
    async fn list_backups(&self) -> Result<Vec<StoredBackup>, AppError> {
        // Makes the folder too, so that already the first copy knows it.
        let folder = self.backup_folder().await?;
        let mut files = self.marked_files(&folder).await?;
        files.retain(|f| !f.name.ends_with(UNCHECKED));
        Ok(files)
    }

    async fn save_backup(&self, name: &str, file: &Path) -> Result<(), AppError> {
        let folder = self.backup_folder().await?;
        self.close_backup_folder(&folder).await?;
        for old in self.marked_files(&folder).await? {
            if old.name.ends_with(UNCHECKED) {
                self.delete_file(&old.id).await?;
            }
        }

        let local = |e: std::io::Error| AppError::Internal(anyhow::anyhow!("read the copy: {e}"));
        let path = file.to_owned();
        let (size, sha256) = tokio::task::spawn_blocking(move || {
            let mut hash = Sha256::new();
            let size = std::io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
            Ok((size, hash.finalize().to_vec()))
        })
        .await
        .map_err(|e| AppError::Internal(e.into()))?
        .map_err(local)?;

        let (key, value) = MARK;
        let metadata = json!({
            "name": format!("{name}{UNCHECKED}"),
            "parents": [folder],
            "appProperties": { key: value },
        });
        let body = tokio::fs::File::open(file).await.map_err(local)?;
        let id = self.upload(metadata, MIME, body, Some(size)).await?;

        if self.stored_sha256(&id).await? != sha256 {
            self.delete_file(&id).await?;
            return Err(AppError::Storage(
                "the copy in Drive differs from the original and was removed".into(),
            ));
        }
        self.update_file(&id, None, Some(name)).await
    }

    async fn delete_backup(&self, backup: &StoredBackup) -> Result<(), AppError> {
        self.delete_file(&backup.id).await
    }
}
