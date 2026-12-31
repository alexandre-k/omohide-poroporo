//! The folders the family sees in Google Drive:
//!
//! ```text
//! おもひでぽろぽろ/
//!   はなこ/2026-12/2026-12-29 2232 3f9a1c.jpg
//!   たろう/2026-12/2026-12-29 2232 3f9a1c.jpg   (shortcut, when both are in the photo)
//!   アプリ用データ/サムネイル, 投稿前, データベースのバックアップ
//! ```
//!
//! An upload waits in 投稿前 until it is posted. `sync` then compares what the database says with
//! what was last filed and changes only the difference, so the same pass files new posts, moves
//! files from the older layout, follows changed tags and names, and retries what Drive refused.
//! Moments refer to files by Drive id, so playback works wherever a file is.
//!
//! The server sees only what it made itself (`drive.file`), so a folder that looks empty may not
//! be. That is why nothing here ever deletes a folder.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, FixedOffset};

use crate::{
    db::{self, MemberRow},
    error::AppError,
};

use super::{
    StorageProvider,
    gdrive::{FOLDER_MIME, GDriveStorage, SHORTCUT_MIME},
    gdrive_convert::converted_name,
};

/// Drive is taken to be down after this many failures in a row, and the pass stops.
const MAX_FAILURES_IN_A_ROW: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Folder {
    Thumbs,
    /// Uploaded, not posted yet.
    Unposted,
    /// See `gdrive_backup`.
    Backups,
    /// The folder around the ones above. Holds the album's keys, see `gdrive_keys`.
    App,
    Person {
        id: String,
        name: String,
        month: String,
    },
}

impl Folder {
    pub(super) fn for_upload(is_thumb: bool) -> Self {
        if is_thumb {
            Folder::Thumbs
        } else {
            Folder::Unposted
        }
    }

    /// (key, name) of every folder on the way down from the root.
    fn path(&self) -> Vec<(String, String)> {
        let step = |key: &str, name: &str| (key.to_string(), name.to_string());
        let mut path = vec![step("album", "おもひでぽろぽろ")];
        match self {
            Folder::Thumbs => path.extend([
                step("app", "アプリ用データ"),
                step("app/thumbs", "サムネイル"),
            ]),
            Folder::Unposted => path.extend([
                step("app", "アプリ用データ"),
                step("app/unposted", "投稿前"),
            ]),
            Folder::Backups => path.extend([
                step("app", "アプリ用データ"),
                step("app/backups", "データベースのバックアップ"),
            ]),
            Folder::App => path.push(step("app", "アプリ用データ")),
            Folder::Person { id, name, month } => {
                path.extend([step(&person_key(id), name), step(&self.key(), month)])
            }
        }
        path
    }

    pub(super) fn key(&self) -> String {
        match self {
            Folder::Thumbs => "app/thumbs".into(),
            Folder::Unposted => "app/unposted".into(),
            Folder::Backups => "app/backups".into(),
            Folder::App => "app".into(),
            Folder::Person { id, month, .. } => format!("{}/{month}", person_key(id)),
        }
    }
}

fn person_key(member_id: &str) -> String {
    format!("person/{member_id}")
}

/// The person whose folder a folder key belongs to.
fn person_of(folder_key: &str) -> Option<&str> {
    folder_key.strip_prefix("person/")?.split('/').next()
}

/// Folder names per member id: the short name, with the full name, if there is one, when two people
/// share it.
fn folder_names(members: &[MemberRow]) -> HashMap<&str, String> {
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for m in members {
        *uses.entry(&m.short_name).or_default() += 1;
    }
    members
        .iter()
        .map(|m| {
            let name = if uses[m.short_name.as_str()] > 1 && !m.full_name.is_empty() {
                format!("{}（{}）", m.short_name, m.full_name)
            } else {
                m.short_name.clone()
            };
            (m.id.as_str(), name)
        })
        .collect()
}

/// The month folder and the file name for a photo, in Japanese time.
pub(super) fn month_and_name(
    captured_at: i64,
    moment_id: &str,
    extension: &str,
) -> (String, String) {
    let japan = FixedOffset::east_opt(9 * 3600).expect("valid offset");
    let taken = DateTime::from_timestamp(captured_at, 0)
        .unwrap_or_default()
        .with_timezone(&japan);
    let unique: String = moment_id.trim_start_matches("m-").chars().take(6).collect();
    (
        taken.format("%Y-%m").to_string(),
        format!("{} {unique}.{extension}", taken.format("%Y-%m-%d %H%M")),
    )
}

/// What a file was last given: its folder key and name.
type Filed = HashMap<String, (String, Option<String>)>;

#[derive(sqlx::FromRow)]
struct MomentFiles {
    id: String,
    author_id: String,
    object_key: String,
    mime_type: String,
    captured_at: i64,
    encrypted: bool,
}

/// Where one moment belongs: the file with the first person, a shortcut with each other one.
struct Plan {
    moment_id: String,
    file_id: String,
    name: String,
    home: Folder,
    links: Vec<(String, Folder)>,
}

#[derive(Default)]
struct Pass {
    /// Folder ids checked in this pass.
    folders: HashMap<String, String>,
    filed: Filed,
    changed: usize,
    failed: usize,
    in_a_row: usize,
}

impl Pass {
    /// Counts a failure and gives up on the pass when Drive seems to be down.
    fn count<T>(&mut self, result: Result<T, AppError>) -> Result<Option<T>, AppError> {
        match result {
            Ok(value) => {
                self.in_a_row = 0;
                Ok(Some(value))
            }
            Err(e) => {
                self.failed += 1;
                self.in_a_row += 1;
                if self.in_a_row >= MAX_FAILURES_IN_A_ROW {
                    return Err(e);
                }
                tracing::warn!(error = %e, "could not file something in Drive, will try again");
                Ok(None)
            }
        }
    }
}

impl GDriveStorage {
    /// Brings Drive in line with the database. Costs no request when nothing changed.
    pub(super) async fn sync(&self) -> Result<(), AppError> {
        let _one_at_a_time = self.sync_lock.lock().await;
        let mut pass = Pass {
            filed: self.filed().await?,
            ..Pass::default()
        };
        let outcome = self.run_pass(&mut pass).await;
        if pass.changed > 0 || pass.failed > 0 {
            tracing::info!(
                changed = pass.changed,
                failed = pass.failed,
                "Drive folders updated"
            );
        }
        outcome
    }

    async fn run_pass(&self, pass: &mut Pass) -> Result<(), AppError> {
        let members = db::list_members_with_retired(&self.db).await?;
        let names = folder_names(&members);

        for (id, name) in &names {
            let renamed = self.rename_folder(&person_key(id), name).await;
            pass.count(renamed)?;
        }

        let plans = self.plans(&members, &names, &pass.filed).await?;
        let mut shortcuts: HashMap<(String, String), String> =
            sqlx::query_as("SELECT moment_id, member_id, drive_id FROM drive_shortcuts")
                .fetch_all(&self.db)
                .await?
                .into_iter()
                .map(|(moment, member, id): (String, String, String)| ((moment, member), id))
                .collect();

        for plan in &plans {
            let placed = self
                .place(pass, &plan.file_id, &plan.home, Some(&plan.name))
                .await;
            if pass.count(placed)? != Some(true) {
                // Not moved, so the links that are there still hold.
                shortcuts.retain(|(moment, _), _| *moment != plan.moment_id);
                continue;
            }
            for (member_id, folder) in &plan.links {
                let known = shortcuts.remove(&(plan.moment_id.clone(), member_id.clone()));
                let linked = self.link(pass, plan, member_id, folder, known).await;
                pass.count(linked)?;
            }
        }

        // What is left belongs to a tag or a moment that is gone.
        for ((moment_id, member_id), id) in shortcuts {
            let removed = self.unlink(&moment_id, &member_id, &id).await;
            pass.count(removed)?;
        }

        // Thumbnails from the older layout, and uploads that were never posted.
        for (id, folder) in self.app_files().await? {
            let placed = self.place(pass, &id, &folder, None).await;
            pass.count(placed)?;
        }

        // The files of deleted moments. A photo can be got back from the trash; a thumbnail there
        // would only be in the way.
        let pending: Vec<(String, bool)> = sqlx::query_as(
            "SELECT p.drive_id, COALESCE(f.folder_key = ?, 0)
             FROM drive_pending_deletes p LEFT JOIN drive_files f ON f.drive_id = p.drive_id",
        )
        .bind(Folder::Thumbs.key())
        .fetch_all(&self.db)
        .await?;
        for (id, is_thumb) in pending {
            let removed = if is_thumb {
                self.delete_object(&id).await
            } else {
                self.trash(&id).await
            };
            pass.count(removed)?;
        }
        Ok(())
    }

    async fn trash(&self, id: &str) -> Result<(), AppError> {
        self.trash_file(id).await?;
        for sql in [
            "DELETE FROM drive_files WHERE drive_id = ?",
            "DELETE FROM drive_encrypted_files WHERE drive_id = ?",
            "DELETE FROM drive_pending_deletes WHERE drive_id = ?",
        ] {
            sqlx::query(sql).bind(id).execute(&self.db).await?;
        }
        Ok(())
    }

    async fn filed(&self) -> Result<Filed, AppError> {
        let rows: Vec<(String, String, Option<String>)> =
            sqlx::query_as("SELECT drive_id, folder_key, name FROM drive_files")
                .fetch_all(&self.db)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(id, folder, name)| (id, (folder, name)))
            .collect())
    }

    async fn plans(
        &self,
        members: &[MemberRow],
        names: &HashMap<&str, String>,
        filed: &Filed,
    ) -> Result<Vec<Plan>, AppError> {
        // A key with a slash was reserved but never uploaded.
        let moments: Vec<MomentFiles> = sqlx::query_as(
            "SELECT id, author_id, object_key, m.mime_type, captured_at,
                    e.drive_id IS NOT NULL AS encrypted
             FROM moments m LEFT JOIN drive_encrypted_files e ON e.drive_id = m.object_key
             WHERE storage_backend = 'gdrive' AND object_key NOT LIKE '%/%'
             ORDER BY created_at",
        )
        .fetch_all(&self.db)
        .await?;
        // Read after the moments, so that a moment posted right now is not seen without its tags.
        let tags: Vec<(String, String)> =
            sqlx::query_as("SELECT moment_id, member_id FROM moment_people")
                .fetch_all(&self.db)
                .await?;
        let tags: HashSet<(String, String)> = tags.into_iter().collect();

        // In the order in which people were added, those who left last. Not in the order of the
        // names: a name that changes must not move files.
        let (current, retired): (Vec<_>, Vec<_>) = members.iter().partition(|m| !m.retired);
        let order: Vec<&str> = current
            .into_iter()
            .chain(retired)
            .map(|m| m.id.as_str())
            .collect();

        let mut plans = Vec::with_capacity(moments.len());
        for moment in moments {
            let mut people: Vec<&str> = order
                .iter()
                .copied()
                .filter(|id| tags.contains(&(moment.id.clone(), id.to_string())))
                .collect();
            if people.is_empty() {
                people.push(&moment.author_id);
            }
            // The file stays with the person it is with for as long as they are tagged.
            let home = filed
                .get(&moment.object_key)
                .and_then(|(folder, _)| person_of(folder))
                .filter(|id| people.contains(id))
                .unwrap_or(people[0]);

            let (month, name) = month_and_name(
                moment.captured_at,
                &moment.id,
                super::ext_from_mime(&moment.mime_type),
            );
            let name = converted_name(&name, moment.encrypted);
            let folder = |id: &str| Folder::Person {
                id: id.to_string(),
                name: names.get(id).cloned().unwrap_or_default(),
                month: month.clone(),
            };
            plans.push(Plan {
                home: folder(home),
                links: people
                    .iter()
                    .filter(|id| **id != home)
                    .map(|id| (id.to_string(), folder(id)))
                    .collect(),
                name,
                moment_id: moment.id,
                file_id: moment.object_key,
            });
        }
        Ok(plans)
    }

    async fn app_files(&self) -> Result<Vec<(String, Folder)>, AppError> {
        let thumbs: Vec<String> = sqlx::query_scalar(
            "SELECT thumb_object_key FROM moments
             WHERE storage_backend = 'gdrive' AND thumb_object_key NOT LIKE '%/%'
             UNION
             SELECT screen_object_key FROM moments
             WHERE storage_backend = 'gdrive' AND screen_object_key NOT LIKE '%/%'
             UNION
             SELECT thumb_object_key FROM uploads
             WHERE backend = 'gdrive' AND status != 'committed' AND thumb_object_key NOT LIKE '%/%'",
        )
        .fetch_all(&self.db)
        .await?;
        let unposted: Vec<String> = sqlx::query_scalar(
            "SELECT object_key FROM uploads
             WHERE backend = 'gdrive' AND status = 'uploaded' AND object_key NOT LIKE '%/%'",
        )
        .fetch_all(&self.db)
        .await?;
        Ok(thumbs
            .into_iter()
            .map(|id| (id, Folder::Thumbs))
            .chain(unposted.into_iter().map(|id| (id, Folder::Unposted)))
            .collect())
    }

    /// Moves and names a file unless that was done before. What someone changed in Drive since
    /// then stays. False when the file is in the trash or gone, which is left alone.
    async fn place(
        &self,
        pass: &mut Pass,
        id: &str,
        folder: &Folder,
        name: Option<&str>,
    ) -> Result<bool, AppError> {
        let key = folder.key();
        let filed = pass.filed.get(id);
        let same_folder = filed.is_some_and(|(filed_key, _)| *filed_key == key);
        let same_name = name.is_none() || filed.is_some_and(|(_, n)| n.as_deref() == name);
        if same_folder && same_name {
            return Ok(true);
        }
        if self.left_alone.lock().await.contains(id) {
            return Ok(false);
        }
        let Some(meta) = self.metadata(id).await?.filter(|m| !m.trashed) else {
            tracing::warn!(
                drive_id = id,
                "file is not in Drive any more, or in its trash"
            );
            self.left_alone.lock().await.insert(id.to_string());
            return Ok(false);
        };

        let parent = if same_folder {
            None
        } else {
            Some(self.folder(folder, &mut pass.folders).await?)
        };
        let parent = parent.filter(|p| !meta.parents.contains(p));
        let new_name = name.filter(|n| !same_name && *n != meta.name);
        if parent.is_some() || new_name.is_some() {
            self.update_file(
                id,
                parent.as_deref().map(|p| (p, &meta.parents[..])),
                new_name,
            )
            .await?;
            pass.changed += 1;
        }
        self.remember_filed(id, &key, name).await?;
        pass.filed
            .insert(id.to_string(), (key, name.map(str::to_string)));
        Ok(true)
    }

    async fn link(
        &self,
        pass: &mut Pass,
        plan: &Plan,
        member_id: &str,
        folder: &Folder,
        known: Option<String>,
    ) -> Result<(), AppError> {
        let id = match known {
            Some(id) => id,
            None => {
                let id = self.new_id("shortcuts").await?;
                sqlx::query(
                    "INSERT INTO drive_shortcuts (moment_id, member_id, drive_id) VALUES (?, ?, ?)",
                )
                .bind(&plan.moment_id)
                .bind(member_id)
                .bind(&id)
                .execute(&self.db)
                .await?;
                id
            }
        };
        if pass.filed.contains_key(&id) || self.metadata(&id).await?.is_some() {
            self.place(pass, &id, folder, Some(&plan.name)).await?;
            return Ok(());
        }

        let parent = self.folder(folder, &mut pass.folders).await?;
        self.create(serde_json::json!({
            "id": id,
            "name": plan.name,
            "mimeType": SHORTCUT_MIME,
            "parents": [parent],
            "shortcutDetails": { "targetId": plan.file_id },
        }))
        .await?;
        pass.changed += 1;
        self.remember_filed(&id, &folder.key(), Some(&plan.name))
            .await
    }

    async fn unlink(&self, moment_id: &str, member_id: &str, id: &str) -> Result<(), AppError> {
        self.delete_object(id).await?;
        sqlx::query("DELETE FROM drive_shortcuts WHERE moment_id = ? AND member_id = ?")
            .bind(moment_id)
            .bind(member_id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub(super) async fn remember_filed(
        &self,
        id: &str,
        folder_key: &str,
        name: Option<&str>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO drive_files (drive_id, folder_key, name) VALUES (?, ?, ?)
             ON CONFLICT(drive_id) DO UPDATE SET folder_key = excluded.folder_key, name = excluded.name",
        )
        .bind(id)
        .bind(folder_key)
        .bind(name)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// Follows a new name in the family list.
    async fn rename_folder(&self, key: &str, name: &str) -> Result<(), AppError> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT drive_id FROM drive_folders WHERE key = ? AND name != ?")
                .bind(key)
                .bind(name)
                .fetch_optional(&self.db)
                .await?;
        let Some((id,)) = row else { return Ok(()) };
        // A folder that is gone gets its new name when it is next needed and made again.
        if self.metadata(&id).await?.is_some() {
            self.update_file(&id, None, Some(name)).await?;
        }
        sqlx::query("UPDATE drive_folders SET name = ? WHERE key = ?")
            .bind(name)
            .bind(key)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// The id of a folder, which is made when it is not there or in the trash. `checked` holds
    /// the ids that were looked at a moment ago.
    pub(super) async fn folder(
        &self,
        folder: &Folder,
        checked: &mut HashMap<String, String>,
    ) -> Result<String, AppError> {
        if let Some(id) = checked.get(&folder.key()) {
            return Ok(id.clone());
        }
        // Two uploads at once must not both find a folder missing and make it twice.
        let _one_at_a_time = self.folder_lock.lock().await;
        // Something inside a trashed folder reads as trashed too, so the last one is enough.
        if let Some(id) = self.existing_folder(&folder.key()).await? {
            checked.insert(folder.key(), id.clone());
            return Ok(id);
        }
        let mut parent = self.cfg.root_folder_id.clone();
        for (key, name) in folder.path() {
            let id = match checked.get(&key) {
                Some(id) => id.clone(),
                None => match self.existing_folder(&key).await? {
                    Some(id) => id,
                    None => self.make_folder(&key, &name, &parent).await?,
                },
            };
            checked.insert(key, id.clone());
            parent = id;
        }
        Ok(parent)
    }

    /// Only looks.
    pub(super) async fn existing_folder(&self, key: &str) -> Result<Option<String>, AppError> {
        let id: Option<String> =
            sqlx::query_scalar("SELECT drive_id FROM drive_folders WHERE key = ?")
                .bind(key)
                .fetch_optional(&self.db)
                .await?;
        let Some(id) = id else { return Ok(None) };
        let live = self.metadata(&id).await?.is_some_and(|m| !m.trashed);
        Ok(live.then_some(id))
    }

    async fn make_folder(&self, key: &str, name: &str, parent: &str) -> Result<String, AppError> {
        let id = self.new_id("files").await?;
        sqlx::query(
            "INSERT INTO drive_folders (key, drive_id, name) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET drive_id = excluded.drive_id, name = excluded.name",
        )
        .bind(key)
        .bind(&id)
        .bind(name)
        .execute(&self.db)
        .await?;
        self.create(serde_json::json!({
            "id": id,
            "name": name,
            "mimeType": FOLDER_MIME,
            "parents": [parent],
        }))
        .await?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_and_names_go_by_japanese_time() {
        // 2026-12-31 15:30 UTC is already the new year in Japan.
        assert_eq!(
            month_and_name(1_798_731_000, "m-3f9a1c77", "mov"),
            ("2027-01".into(), "2027-01-01 0030 3f9a1c.mov".into())
        );
        // A date no calendar holds still gives a name.
        assert_eq!(month_and_name(i64::MAX, "m-3f9a1c77", "jpg").0, "1970-01");
    }
}
