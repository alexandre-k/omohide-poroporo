use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::{auth::session::AuthMember, error::AppError, state::AppState};

#[derive(Debug, Serialize)]
pub struct NotificationDto {
    pub id: String,
    pub moment_id: Option<String>,
    pub author_name: String,
    pub author_avatar: String,
    pub target_label: String,
    pub media_label: String,
    pub thumbnail_url: String,
    pub unread: bool,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct SubscriberDto {
    pub id: String,
    pub name: String,
    pub role_label: String,
    pub avatar: String,
    pub enabled: bool,
    pub notify_line: bool,
    pub notify_ntfy: bool,
    pub notify_memories: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSubscriberRequest {
    pub enabled: Option<bool>,
    pub notify_line: Option<bool>,
    pub notify_ntfy: Option<bool>,
    /// "On this day" messages on LINE.
    pub notify_memories: Option<bool>,
}

/// id, moment id, author name, author avatar, target, media, thumbnail, created at, read at
type NotificationRow = (
    String,
    Option<String>,
    String,
    String,
    String,
    String,
    String,
    i64,
    Option<i64>,
);

/// id, name, role label, avatar, then the switches: all, LINE, ntfy, "on this day"
type SubscriberRow = (String, String, String, String, i64, i64, i64, i64);

pub async fn list_notifications(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Vec<NotificationDto>>, AppError> {
    let rows: Vec<NotificationRow> =
        sqlx::query_as(
            "SELECT n.id, n.moment_id, m.full_name, m.avatar_url, n.target_label, n.media_label, n.thumbnail_url, n.created_at, nr.read_at
             FROM notifications n
             JOIN members m ON m.id = n.author_id
             LEFT JOIN notification_reads nr ON nr.notification_id = n.id AND nr.member_id = ?
             ORDER BY n.created_at DESC
             LIMIT 100",
        )
        .bind(&auth.member.id)
        .fetch_all(&state.db)
        .await?;

    let items = rows
        .into_iter()
        .map(
            |(
                id,
                moment_id,
                author_name,
                author_avatar,
                target_label,
                media_label,
                thumbnail_url,
                created_at,
                read_at,
            )| {
                NotificationDto {
                    id,
                    moment_id,
                    author_name,
                    author_avatar,
                    target_label,
                    media_label,
                    thumbnail_url,
                    unread: read_at.is_none(),
                    created_at,
                }
            },
        )
        .collect();

    Ok(Json(items))
}

pub async fn mark_all_read(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<serde_json::Value>, AppError> {
    let now = Utc::now().timestamp();
    sqlx::query(
        "INSERT OR IGNORE INTO notification_reads (notification_id, member_id, read_at)
         SELECT id, ?, ? FROM notifications",
    )
    .bind(&auth.member.id)
    .bind(now)
    .execute(&state.db)
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn mark_one_read(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(notification_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    sqlx::query(
        "INSERT OR IGNORE INTO notification_reads (notification_id, member_id, read_at)
         VALUES (?, ?, ?)",
    )
    .bind(&notification_id)
    .bind(&auth.member.id)
    .bind(Utc::now().timestamp())
    .execute(&state.db)
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn list_subscribers(
    State(state): State<AppState>,
    _auth: AuthMember,
) -> Result<Json<Vec<SubscriberDto>>, AppError> {
    let rows: Vec<SubscriberRow> = sqlx::query_as(
        "SELECT m.id, m.full_name, s.role_label, m.avatar_url, s.enabled, s.notify_line, s.notify_ntfy, s.notify_memories
         FROM subscriber_settings s
         JOIN members m ON m.id = s.member_id
         WHERE m.retired = 0 AND m.can_login = 1
         ORDER BY m.sort_order ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let subs = rows
        .into_iter()
        .map(
            |(id, name, role_label, avatar, enabled, notify_line, notify_ntfy, notify_memories)| {
                SubscriberDto {
                    id,
                    name,
                    role_label,
                    avatar,
                    enabled: enabled != 0,
                    notify_line: notify_line != 0,
                    notify_ntfy: notify_ntfy != 0,
                    notify_memories: notify_memories != 0,
                }
            },
        )
        .collect();

    Ok(Json(subs))
}

pub async fn update_subscriber(
    State(state): State<AppState>,
    _auth: AuthMember,
    Path(member_id): Path<String>,
    Json(req): Json<UpdateSubscriberRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let existing: Option<(i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT enabled, notify_line, notify_ntfy, notify_memories FROM subscriber_settings WHERE member_id = ?",
    )
    .bind(&member_id)
    .fetch_optional(&state.db)
    .await?;

    let (cur_en, cur_line, cur_ntfy, cur_memories) =
        existing.ok_or_else(|| AppError::NotFound("Subscriber not found".into()))?;

    let enabled = req.enabled.map(i64::from).unwrap_or(cur_en);
    let notify_line = req.notify_line.map(i64::from).unwrap_or(cur_line);
    let notify_ntfy = req.notify_ntfy.map(i64::from).unwrap_or(cur_ntfy);
    let notify_memories = req.notify_memories.map(i64::from).unwrap_or(cur_memories);

    sqlx::query(
        "UPDATE subscriber_settings SET enabled = ?, notify_line = ?, notify_ntfy = ?, notify_memories = ? WHERE member_id = ?",
    )
    .bind(enabled)
    .bind(notify_line)
    .bind(notify_ntfy)
    .bind(notify_memories)
    .bind(&member_id)
    .execute(&state.db)
    .await?;

    Ok(Json(serde_json::json!({
        "ok": true,
        "enabled": enabled != 0,
        "notify_line": notify_line != 0,
        "notify_ntfy": notify_ntfy != 0,
        "notify_memories": notify_memories != 0,
    })))
}
