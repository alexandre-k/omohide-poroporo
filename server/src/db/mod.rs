use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{
    SqliteConnection, SqliteExecutor, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::str::FromStr;
use uuid::Uuid;

use crate::{
    family::{FamilyMember, FamilyRole, parse_members},
    reading::sort_key,
};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MemberRow {
    pub id: String,
    pub line_user_id: Option<String>,
    /// What the album calls them everywhere.
    pub short_name: String,
    /// Empty when nobody gave one.
    pub full_name: String,
    /// How `short_name` is read, in hiragana. Empty when nobody gave it or it is in kana anyway.
    pub reading: String,
    pub role: String,
    pub avatar_url: String,
    pub cover_url: String,
    pub can_login: bool,
    /// Off the list. The row stays for the photos, comments and the LINE account that belong to it.
    pub retired: bool,
    /// When an owner took them off the list in the album.
    pub removed_at: Option<i64>,
    pub created_at: i64,
}

impl MemberRow {
    /// Whether this person may edit or delete what `made_by` made.
    pub fn can_change(&self, made_by: &str) -> bool {
        self.id == made_by || self.role == "owner"
    }

    pub fn family_role(&self) -> FamilyRole {
        match (self.can_login, self.role.as_str()) {
            (false, _) => FamilyRole::Album,
            (true, "owner") => FamilyRole::Owner,
            (true, _) => FamilyRole::Member,
        }
    }

    pub fn full_or_short_name(&self) -> &str {
        if self.full_name.is_empty() {
            &self.short_name
        } else {
            &self.full_name
        }
    }
}

/// What somebody typed as a person's names, tidied up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub short: String,
    /// Empty when it was left out.
    pub full: String,
    /// Of the short name. Empty when it was left out or is not needed.
    pub reading: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SessionRow {
    pub member_id: Option<String>,
    pub line_user_id: String,
    pub line_display_name: String,
    pub line_picture_url: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UploadRow {
    pub id: String,
    pub member_id: String,
    pub backend: String,
    pub object_key: String,
    pub thumb_object_key: Option<String>,
    pub mime_type: String,
    pub thumb_mime_type: Option<String>,
    pub size_bytes: i64,
    pub media_type: String,
    pub status: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MomentRow {
    pub id: String,
    pub author_id: String,
    pub media_type: String,
    pub duration_sec: Option<i64>,
    pub title: String,
    pub caption: String,
    pub storage_backend: String,
    pub object_key: String,
    pub thumb_object_key: Option<String>,
    /// The photo in the size of a screen.
    pub screen_object_key: Option<String>,
    pub mime_type: String,
    pub captured_at: i64,
    pub created_at: i64,
    pub date_is_guess: bool,
    pub place: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub camera: Option<String>,
}

/// `family_setting` is what `FAMILY_MEMBERS` says, if it is still there.
pub async fn init_pool(database_url: &str, family_setting: Option<&str>) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    prepare_family(&pool, family_setting).await?;

    Ok(pool)
}

/// Migrates, and hands the family over from the setting to the album.
///
/// `FAMILY_MEMBERS` is applied one last time. From then on the album keeps the list and the
/// setting is ignored, whatever it says, so that nobody whom an owner removed comes back with the
/// next start. An album without either has no one in it: `found_album` takes its first owner.
async fn prepare_family(pool: &SqlitePool, setting: Option<&str>) -> Result<()> {
    // A mistake in the setting has to show before anything in the database changes.
    let family = match (setting, keeps_family(pool).await?) {
        (Some(_), true) => {
            tracing::info!(
                "FAMILY_MEMBERS is ignored: the family is managed in the album. \
                 The setting can be removed"
            );
            None
        }
        (Some(setting), false) => Some(parse_members(setting)?),
        (None, _) => None,
    };

    sqlx::migrate!("./migrations").run(pool).await?;

    if let Some(family) = family {
        sync_members(pool, &family).await?;
        tracing::info!(
            people = family.len(),
            "the family moved from FAMILY_MEMBERS into the album"
        );
    }
    fill_in_sort_keys(pool).await?;
    // Also for a database copy from the time when the setting was in use.
    sqlx::query(
        "INSERT OR IGNORE INTO family_list (id, kept_here_since)
         SELECT 1, ? WHERE EXISTS (SELECT 1 FROM members WHERE role = 'owner' AND retired = 0)",
    )
    .bind(Utc::now().timestamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// For people from before there was an order by name, and for names that `FAMILY_MEMBERS` brought.
async fn fill_in_sort_keys(pool: &SqlitePool) -> Result<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let people: Vec<(String, String, String, String)> =
        sqlx::query_as("SELECT id, short_name, reading, sort_key FROM members")
            .fetch_all(&mut *tx)
            .await?;
    for (id, short_name, reading, old) in people {
        let key = sort_key(&short_name, &reading);
        if key != old {
            sqlx::query("UPDATE members SET sort_key = ? WHERE id = ?")
                .bind(key)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Whether the album has the list. Works before the migrations have run.
async fn keeps_family(pool: &SqlitePool) -> Result<bool> {
    let table: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'family_list')",
    )
    .fetch_one(pool)
    .await?;
    Ok(table
        && sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM family_list)")
            .fetch_one(pool)
            .await?)
}

/// Makes the members table match `FAMILY_MEMBERS`. Nobody's photos are deleted: a person who is
/// no longer listed is only retired while anything still refers to them.
pub async fn sync_members(pool: &SqlitePool, family: &[FamilyMember]) -> Result<()> {
    let mut tx = pool.begin().await?;
    let now = Utc::now().timestamp();

    sqlx::query("UPDATE members SET retired = 1")
        .execute(&mut *tx)
        .await?;

    for (order, member) in family.iter().enumerate() {
        sqlx::query(
            "INSERT INTO members (id, short_name, full_name, role, can_login, sort_order, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                 short_name = excluded.short_name,
                 full_name = excluded.full_name,
                 role = excluded.role,
                 can_login = excluded.can_login,
                 sort_order = excluded.sort_order,
                 retired = 0",
        )
        .bind(&member.id)
        .bind(&member.short_name)
        .bind(&member.full_name)
        .bind(member.role.db_role())
        .bind(member.role.can_login())
        .bind(order as i64)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        label_role(&mut tx, &member.id, member.role).await?;
    }

    forget_people_without_traces(&mut tx).await?;

    tx.commit().await?;
    Ok(())
}

/// For `members`: whether the row holds a login or anything in the album.
pub const LEAVES_TRACES: &str = "line_user_id IS NOT NULL
    OR id IN (SELECT author_id FROM moments)
    OR id IN (SELECT member_id FROM uploads)
    OR id IN (SELECT member_id FROM moment_people)
    OR id IN (SELECT member_id FROM comments)
    OR id IN (SELECT member_id FROM hearts)";

/// Deleting a member cascades to everything they made, so of the people off the list only those
/// go who have nothing in the album.
pub async fn forget_people_without_traces(tx: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    sqlx::query(&format!(
        "DELETE FROM members WHERE retired = 1 AND NOT ({LEAVES_TRACES})"
    ))
    .execute(tx)
    .await?;
    Ok(())
}

/// The role as shown under 通知. The person's own on/off choice survives.
pub async fn label_role(
    tx: &mut SqliteConnection,
    member_id: &str,
    role: FamilyRole,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO subscriber_settings (member_id, enabled, role_label) VALUES (?, ?, ?)
         ON CONFLICT(member_id) DO UPDATE SET role_label = excluded.role_label",
    )
    .bind(member_id)
    .bind(role.can_login())
    .bind(role.label())
    .execute(tx)
    .await?;
    Ok(())
}

/// An album without an owner is one that nobody has started yet: owners cannot leave by
/// themselves, so one always stays.
pub async fn has_owner(db: impl SqliteExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM members WHERE role = 'owner' AND retired = 0)")
        .fetch_one(db)
        .await
}

/// Makes a LINE account the first owner of an album without one. Returns the new member's id, or
/// nothing when somebody else was faster.
pub async fn found_album(
    pool: &SqlitePool,
    names: &Names,
    line_user_id: &str,
    picture_url: &str,
) -> Result<Option<String>, sqlx::Error> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    if has_owner(&mut *tx).await? {
        return Ok(None);
    }
    let id = add_member(&mut tx, names, FamilyRole::Owner).await?;
    for sql in [
        "UPDATE members SET line_user_id = NULL WHERE line_user_id = ?1 AND id != ?2",
        "UPDATE members SET line_user_id = ?1 WHERE id = ?2",
        "UPDATE sessions SET member_id = ?2 WHERE line_user_id = ?1",
    ] {
        sqlx::query(sql)
            .bind(line_user_id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE members SET avatar_url = ? WHERE id = ?")
        .bind(picture_url)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO family_list (id, kept_here_since) VALUES (1, ?)")
        .bind(Utc::now().timestamp())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(id))
}

/// Adds a new person. Photos of several people stay in the Drive folder of whoever was here first.
pub async fn add_member(
    tx: &mut SqliteConnection,
    names: &Names,
    role: FamilyRole,
) -> Result<String, sqlx::Error> {
    let id = format!("p-{}", &Uuid::new_v4().simple().to_string()[..16]);
    sqlx::query(
        "INSERT INTO members (id, short_name, full_name, reading, sort_key, role, can_login, sort_order, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM members), ?)",
    )
    .bind(&id)
    .bind(&names.short)
    .bind(&names.full)
    .bind(&names.reading)
    .bind(sort_key(&names.short, &names.reading))
    .bind(role.db_role())
    .bind(role.can_login())
    .bind(Utc::now().timestamp())
    .execute(&mut *tx)
    .await?;
    label_role(tx, &id, role).await?;
    Ok(id)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Claim {
    Done,
    /// Another account holds the member, or they are no longer someone who logs in.
    Unavailable,
    /// See `may_join`.
    ShutOut,
}

/// False for the LINE account of somebody whom an owner removed, or decided to have no login.
/// They know the invite code, which alone would let them back in under a name that nobody has
/// taken yet.
pub async fn may_join(
    db: impl SqliteExecutor<'_>,
    line_user_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS (
             SELECT 1 FROM members
             WHERE line_user_id = ? AND (removed_at IS NOT NULL OR (retired = 0 AND can_login = 0))
         )",
    )
    .bind(line_user_id)
    .fetch_one(db)
    .await
}

/// Links a LINE account to a member. Whatever that account uploaded under a retired member moves
/// along.
pub async fn claim_member(
    pool: &SqlitePool,
    member_id: &str,
    line_user_id: &str,
    picture_url: &str,
) -> Result<Claim, sqlx::Error> {
    // The write lock from the start, so that nobody is removed between the checks and the writes.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    if !may_join(&mut *tx, line_user_id).await? {
        return Ok(Claim::ShutOut);
    }

    let previous: Option<(String, bool)> =
        sqlx::query_as("SELECT id, retired FROM members WHERE line_user_id = ? AND id != ?")
            .bind(line_user_id)
            .bind(member_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((old_id, retired)) = previous {
        sqlx::query("UPDATE members SET line_user_id = NULL WHERE id = ?")
            .bind(&old_id)
            .execute(&mut *tx)
            .await?;
        if retired {
            // OR IGNORE leaves rows the new member already has; the DELETE below cascades to them.
            for sql in [
                "UPDATE moments SET author_id = ? WHERE author_id = ?",
                "UPDATE uploads SET member_id = ? WHERE member_id = ?",
                "UPDATE notifications SET author_id = ? WHERE author_id = ?",
                "UPDATE notifications SET recipient_id = ? WHERE recipient_id = ?",
                "UPDATE comments SET member_id = ? WHERE member_id = ?",
                "UPDATE OR IGNORE hearts SET member_id = ? WHERE member_id = ?",
                "UPDATE share_links SET created_by = ? WHERE created_by = ?",
                "UPDATE share_links SET target_ids_json = json_array(?)
                 WHERE scope = 'album' AND target_ids_json = json_array(?)",
                "UPDATE OR IGNORE moment_people SET member_id = ? WHERE member_id = ?",
                "UPDATE OR IGNORE notification_reads SET member_id = ? WHERE member_id = ?",
                "UPDATE OR IGNORE album_subscriptions SET subscriber_member_id = ?
                 WHERE subscriber_member_id = ?",
                "UPDATE OR IGNORE album_subscriptions SET album_member_id = ?
                 WHERE album_member_id = ?",
                "UPDATE sessions SET member_id = ? WHERE member_id = ?",
            ] {
                sqlx::query(sql)
                    .bind(member_id)
                    .bind(&old_id)
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("DELETE FROM members WHERE id = ?")
                .bind(&old_id)
                .execute(&mut *tx)
                .await?;
        }
    }

    let claimed = sqlx::query(
        "UPDATE members
         SET line_user_id = ?, avatar_url = CASE WHEN avatar_url = '' THEN ? ELSE avatar_url END
         WHERE id = ? AND retired = 0 AND can_login = 1
           AND (line_user_id IS NULL OR line_user_id = ?)",
    )
    .bind(line_user_id)
    .bind(picture_url)
    .bind(member_id)
    .bind(line_user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !claimed {
        tx.rollback().await?;
        return Ok(Claim::Unavailable);
    }

    // Every device this LINE account is signed in on.
    sqlx::query("UPDATE sessions SET member_id = ? WHERE line_user_id = ?")
        .bind(member_id)
        .bind(line_user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Claim::Done)
}

pub async fn get_member_by_id(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members WHERE id = ? AND retired = 0")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn get_member_by_line_id(
    pool: &SqlitePool,
    line_user_id: &str,
) -> Result<Option<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>(
        "SELECT * FROM members WHERE line_user_id = ? AND retired = 0 AND can_login = 1",
    )
    .bind(line_user_id)
    .fetch_optional(pool)
    .await
}

/// The size of the photos and videos in the album, from what the browsers announced. Without
/// previews, backups and the trash.
pub async fn posted_bytes(pool: &SqlitePool, backend: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(u.size_bytes), 0) FROM moments m
         JOIN uploads u ON u.object_key = m.object_key
         WHERE m.storage_backend = ?",
    )
    .bind(backend)
    .fetch_one(pool)
    .await
}

/// The current family in あいうえお order. Queries of their own that list people for somebody to
/// read sort in the same way.
pub async fn list_members(pool: &SqlitePool) -> Result<Vec<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>(
        "SELECT * FROM members WHERE retired = 0 ORDER BY sort_key, sort_order, id",
    )
    .fetch_all(pool)
    .await
}

/// Also people who left the list but whose photos are still here. In the order in which they were
/// added, which is the one that Drive goes by.
pub async fn list_members_with_retired(pool: &SqlitePool) -> Result<Vec<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members ORDER BY sort_order ASC, id ASC")
        .fetch_all(pool)
        .await
}

#[cfg(test)]
mod tests;
