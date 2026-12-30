//! Copies of the database in the app's own part of the album folder:
//!
//! ```text
//! おもひでぽろぽろ/アプリ用データ/データベースのバックアップ/omohide-2026-12-29.db
//! ```
//!
//! With encryption on the names end in `.db.age`. They hold the family's names, LINE ids and share links, so the folder does not pass on who
//! the album folder is shared with. Only files with this app's own mark are listed or deleted,
//! and no copy's Drive id is ever written to the database, so the app has no way to serve one.

use std::{collections::HashMap, path::Path};

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncReadExt;

use crate::{
    backup::{BackupStore, StoredBackup},
    error::AppError,
};

use super::{
    gdrive::GDriveStorage,
    gdrive_album::Folder,
    gdrive_convert::{Copy, converted_name},
    gdrive_encryption::storage_error,
};

const MIME: &str = "application/vnd.sqlite3";
/// Only this app can see or set it.
pub(super) const MARK: &str = "omohideKind";
pub(super) const BACKUP: &str = "database-backup";
/// Stays on the name until the stored bytes were compared with the original.
pub(super) const UNCHECKED: &str = ".unchecked";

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

    pub(super) async fn marked_files(
        &self,
        folder: &str,
        kind: &str,
    ) -> Result<Vec<StoredBackup>, AppError> {
        let q = format!(
            "'{folder}' in parents and trashed = false \
             and appProperties has {{ key='{MARK}' and value='{kind}' }}"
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
                .ok_or_else(|| AppError::Storage("Drive file list: folder is gone".into()))?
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

    fn backup_metadata(folder: &str, name: &str) -> serde_json::Value {
        json!({
            "name": format!("{name}{UNCHECKED}"),
            "parents": [folder],
            "appProperties": { MARK: BACKUP },
        })
    }

    /// Copies from before encryption was turned on hold as much as today's. Part of converting
    /// the older photos.
    pub(super) async fn encrypt_old_backups(&self) -> Result<(), AppError> {
        let folder = self.backup_folder().await?;
        let mut stored = self.marked_files(&folder, BACKUP).await?;
        stored.retain(|b| !b.name.ends_with(UNCHECKED));
        for old in &stored {
            let name = converted_name(&old.name, true);
            if name == old.name {
                continue;
            }
            // Otherwise only moving the old one to the trash was left to do.
            if !stored.iter().any(|b| b.name == name) {
                let size = self.metadata(&old.id).await?.and_then(|m| m.size);
                let size = size
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| AppError::Storage("Drive gave no size".into()))?;
                let seal = self
                    .keys()?
                    .seal()
                    .map_err(storage_error("encrypt a backup"))?;
                let copy = Copy {
                    metadata: Self::backup_metadata(&folder, &name),
                    mime_type: MIME,
                    seal: Some(&seal),
                    size,
                };
                let original = self.stored_bytes(&old.id, 0..size).await?;
                let id = self
                    .store_checked(copy, original.map_err(std::io::Error::other))
                    .await?;
                self.update_file(&id, None, Some(&name)).await?;
            }
            self.trash_file(&old.id).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl BackupStore for GDriveStorage {
    async fn list_backups(&self) -> Result<Vec<StoredBackup>, AppError> {
        // Makes the folder too, so that already the first copy knows it.
        let folder = self.backup_folder().await?;
        let mut files = self.marked_files(&folder, BACKUP).await?;
        files.retain(|f| !f.name.ends_with(UNCHECKED));
        for file in &mut files {
            file.name = converted_name(&file.name, false);
        }
        Ok(files)
    }

    async fn save_backup(&self, name: &str, file: &Path) -> Result<(), AppError> {
        // An encrypted copy is worth nothing when the keys that open it are gone from Drive.
        self.keep_album_keys().await?;
        let folder = self.backup_folder().await?;
        self.close_backup_folder(&folder).await?;
        for old in self.marked_files(&folder, BACKUP).await? {
            if old.name.ends_with(UNCHECKED) {
                self.delete_file(&old.id).await?;
            }
        }

        let local = |e: std::io::Error| AppError::Internal(anyhow::anyhow!("read the copy: {e}"));
        let file = tokio::fs::File::open(file).await.map_err(local)?;
        let size = file.metadata().await.map_err(local)?.len();
        let seal = match self.encrypts_new_files().await? {
            true => Some(
                self.keys()?
                    .seal()
                    .map_err(storage_error("encrypt a backup"))?,
            ),
            false => None,
        };
        let name = converted_name(name, seal.is_some());
        let copy = Copy {
            metadata: Self::backup_metadata(&folder, &name),
            mime_type: MIME,
            seal: seal.as_ref(),
            size,
        };
        let id = self.store_checked(copy, bytes_of(file)).await?;
        self.update_file(&id, None, Some(&name)).await
    }

    async fn delete_backup(&self, backup: &StoredBackup) -> Result<(), AppError> {
        self.delete_file(&backup.id).await
    }
}

fn bytes_of(file: tokio::fs::File) -> impl Stream<Item = std::io::Result<Bytes>> {
    stream::try_unfold(file, |mut file| async move {
        let mut part = BytesMut::with_capacity(64 * 1024);
        let read = file.read_buf(&mut part).await?;
        Ok((read > 0).then(|| (part.freeze(), file)))
    })
}
