use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::str::FromStr;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MemberRow {
    pub id: String,
    pub line_user_id: Option<String>,
    pub short_name: String,
    pub full_name: String,
    pub email: String,
    pub role: String,
    pub avatar_url: String,
    pub cover_url: String,
    pub can_login: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SessionRow {
    pub id_hash: String,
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
    pub object_key: String,
    pub thumb_object_key: Option<String>,
    pub mime_type: String,
    pub captured_at: i64,
    pub created_at: i64,
}

pub async fn init_pool(database_url: &str) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    seed_default_members(&pool).await?;

    Ok(pool)
}

async fn seed_default_members(pool: &SqlitePool) -> Result<()> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM members")
        .fetch_one(pool)
        .await?;

    if count > 0 {
        return Ok(());
    }

    let now = Utc::now().timestamp();
    let defaults = [
        (
            "milo",
            "ミロ",
            "ミロ・チェン",
            "milo@chen.family",
            "member",
            0i64,
        ),
        (
            "maya",
            "マヤ",
            "マヤ・チェン",
            "maya@chen.family",
            "owner",
            1i64,
        ),
        (
            "leo",
            "レオ",
            "レオ・チェン",
            "leo@chen.family",
            "member",
            1i64,
        ),
        (
            "lin",
            "おばあちゃん",
            "リンおばあちゃん",
            "lin@chen.family",
            "member",
            1i64,
        ),
    ];

    for (id, short_name, full_name, email, role, can_login) in defaults {
        sqlx::query(
            "INSERT INTO members (id, short_name, full_name, email, role, can_login, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(short_name)
        .bind(full_name)
        .bind(email)
        .bind(role)
        .bind(can_login)
        .bind(now)
        .execute(pool)
        .await?;

        let role_label = if role == "owner" {
            "オーナー · 即時通知"
        } else if can_login == 1 {
            "メンバー · 即時通知"
        } else {
            "アルバム対象"
        };

        sqlx::query(
            "INSERT OR IGNORE INTO subscriber_settings (member_id, enabled, notify_line, notify_ntfy, role_label)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(can_login)
        .bind(can_login)
        .bind(can_login)
        .bind(role_label)
        .execute(pool)
        .await?;
    }

    Ok(())
}

pub async fn get_member_by_id(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn get_member_by_line_id(
    pool: &SqlitePool,
    line_user_id: &str,
) -> Result<Option<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members WHERE line_user_id = ?")
        .bind(line_user_id)
        .fetch_optional(pool)
        .await
}

pub async fn list_members(pool: &SqlitePool) -> Result<Vec<MemberRow>, sqlx::Error> {
    sqlx::query_as::<_, MemberRow>("SELECT * FROM members ORDER BY created_at ASC, id ASC")
        .fetch_all(pool)
        .await
}
