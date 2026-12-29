use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::str::FromStr;

use crate::family::FamilyMember;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MemberRow {
    pub id: String,
    pub line_user_id: Option<String>,
    /// What the album calls them everywhere.
    pub short_name: String,
    /// Empty when nobody gave one.
    pub full_name: String,
    pub role: String,
    pub avatar_url: String,
    pub cover_url: String,
    pub can_login: bool,
    pub retired: bool,
    pub created_at: i64,
}

impl MemberRow {
    /// Whether this person may edit or delete what `made_by` made.
    pub fn can_change(&self, made_by: &str) -> bool {
        self.id == made_by || self.role == "owner"
    }

    pub fn full_or_short_name(&self) -> &str {
        if self.full_name.is_empty() {
            &self.short_name
        } else {
            &self.full_name
        }
    }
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
    pub mime_type: String,
    pub captured_at: i64,
    pub created_at: i64,
    pub date_is_guess: bool,
    pub place: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub camera: Option<String>,
}

pub async fn init_pool(database_url: &str, family: &[FamilyMember]) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    sync_members(&pool, family).await?;

    Ok(pool)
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

        // The person's own on/off choice survives; only the label follows the role.
        sqlx::query(
            "INSERT INTO subscriber_settings (member_id, enabled, role_label) VALUES (?, ?, ?)
             ON CONFLICT(member_id) DO UPDATE SET role_label = excluded.role_label",
        )
        .bind(&member.id)
        .bind(member.role.can_login())
        .bind(member.role.label())
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "DELETE FROM members
         WHERE retired = 1
           AND line_user_id IS NULL
           AND id NOT IN (SELECT author_id FROM moments)
           AND id NOT IN (SELECT member_id FROM uploads)
           AND id NOT IN (SELECT member_id FROM moment_people)
           AND id NOT IN (SELECT member_id FROM comments)
           AND id NOT IN (SELECT member_id FROM hearts)",
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Links a LINE account to a member. Whatever that account uploaded under a retired member moves
/// along. Returns false when another account already holds the member.
pub async fn claim_member(
    pool: &SqlitePool,
    member_id: &str,
    line_user_id: &str,
    picture_url: &str,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;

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
         WHERE id = ? AND (line_user_id IS NULL OR line_user_id = ?)",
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
        return Ok(false);
    }

    // Every device this LINE account is signed in on.
    sqlx::query("UPDATE sessions SET member_id = ? WHERE line_user_id = ?")
        .bind(member_id)
        .bind(line_user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(true)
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

/// The current family, in the order of `FAMILY_MEMBERS`.
pub async fn list_members(pool: &SqlitePool) -> Result<Vec<MemberRow>, sqlx::Error> {
    let mut members = list_members_with_retired(pool).await?;
    members.retain(|m| !m.retired);
    Ok(members)
}

/// Also people who left the list but whose photos are still here.
pub async fn list_members_with_retired(pool: &SqlitePool) -> Result<Vec<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members ORDER BY sort_order ASC, id ASC")
        .fetch_all(pool)
        .await
}

#[cfg(test)]
mod tests;
