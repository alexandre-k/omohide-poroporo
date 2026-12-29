//! Hearts and comments. Only signed-in members get here; share links never show any of this.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use uuid::Uuid;

use crate::{auth::session::AuthMember, db::MemberRow, error::AppError, state::AppState};

const MAX_COMMENT_CHARS: usize = 500;
const MAX_MOMENTS_PER_REQUEST: usize = 100;

#[derive(Debug, Default, Serialize)]
pub struct ReactionsDto {
    /// The person asking gave a heart.
    pub hearted: bool,
    /// Everyone else who did, first one first.
    pub heart_names: Vec<String>,
    /// Oldest first.
    pub comments: Vec<CommentDto>,
}

#[derive(Debug, Serialize)]
pub struct CommentDto {
    pub id: String,
    pub author_name: String,
    pub author_avatar: String,
    pub body: String,
    pub can_delete: bool,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct ReactionsQuery {
    /// Moment ids, separated by commas.
    pub moments: String,
}

#[derive(Debug, Deserialize)]
pub struct AddCommentRequest {
    pub body: String,
}

#[derive(sqlx::FromRow)]
struct CommentRow {
    id: String,
    moment_id: String,
    member_id: String,
    short_name: String,
    avatar_url: String,
    body: String,
    created_at: i64,
}

/// The reactions to several moments at once, by moment id.
pub async fn list_reactions(
    State(state): State<AppState>,
    auth: AuthMember,
    Query(query): Query<ReactionsQuery>,
) -> Result<Json<HashMap<String, ReactionsDto>>, AppError> {
    let ids: Vec<&str> = query.moments.split(',').filter(|s| !s.is_empty()).collect();
    if ids.len() > MAX_MOMENTS_PER_REQUEST {
        return Err(AppError::BadRequest("Too many moments".into()));
    }
    Ok(Json(load_reactions(&state, &auth.member, &ids).await?))
}

pub async fn give_heart(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
) -> Result<Json<ReactionsDto>, AppError> {
    let poster = poster_of(&state, &moment_id).await?;
    let now = Utc::now().timestamp();

    let mut tx = state.db.begin().await?;
    let is_new = sqlx::query(
        "INSERT OR IGNORE INTO hearts (moment_id, member_id, created_at) VALUES (?, ?, ?)",
    )
    .bind(&moment_id)
    .bind(&auth.member.id)
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if is_new && poster != auth.member.id {
        // Replaced rather than updated, so that it is unread and on top again.
        delete_heart_news(&mut tx, &moment_id).await?;
        add_news(&state, &mut tx, "hearts", &moment_id, &auth, &poster, None).await?;
    }
    tx.commit().await?;

    reactions_to(&state, &auth, &moment_id).await
}

pub async fn take_back_heart(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
) -> Result<Json<ReactionsDto>, AppError> {
    let poster = poster_of(&state, &moment_id).await?;

    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM hearts WHERE moment_id = ? AND member_id = ?")
        .bind(&moment_id)
        .bind(&auth.member.id)
        .execute(&mut *tx)
        .await?;
    let last_left: Option<String> = sqlx::query_scalar(
        "SELECT member_id FROM hearts WHERE moment_id = ? AND member_id != ?
         ORDER BY created_at DESC, rowid DESC LIMIT 1",
    )
    .bind(&moment_id)
    .bind(&poster)
    .fetch_optional(&mut *tx)
    .await?;
    match last_left {
        Some(member_id) => {
            sqlx::query(
                "UPDATE notifications SET author_id = ? WHERE moment_id = ? AND kind = 'hearts'",
            )
            .bind(member_id)
            .bind(&moment_id)
            .execute(&mut *tx)
            .await?;
        }
        None => delete_heart_news(&mut tx, &moment_id).await?,
    }
    tx.commit().await?;

    reactions_to(&state, &auth, &moment_id).await
}

pub async fn add_comment(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
    Json(req): Json<AddCommentRequest>,
) -> Result<Json<ReactionsDto>, AppError> {
    let body = req.body.trim();
    if body.is_empty() || body.chars().count() > MAX_COMMENT_CHARS {
        return Err(AppError::BadRequest(format!(
            "A comment has 1 to {MAX_COMMENT_CHARS} characters"
        )));
    }
    let poster = poster_of(&state, &moment_id).await?;
    let comment_id = format!("c-{}", Uuid::new_v4().simple());

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO comments (id, moment_id, member_id, body, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&comment_id)
    .bind(&moment_id)
    .bind(&auth.member.id)
    .bind(body)
    .bind(Utc::now().timestamp())
    .execute(&mut *tx)
    .await?;
    if poster != auth.member.id {
        let comment = Some(comment_id.as_str());
        add_news(
            &state, &mut tx, "comment", &moment_id, &auth, &poster, comment,
        )
        .await?;
    }
    tx.commit().await?;

    reactions_to(&state, &auth, &moment_id).await
}

/// Its news goes with it.
pub async fn delete_comment(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(comment_id): Path<String>,
) -> Result<Json<ReactionsDto>, AppError> {
    let (moment_id, author_id): (String, String) =
        sqlx::query_as("SELECT moment_id, member_id FROM comments WHERE id = ?")
            .bind(&comment_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Comment not found".into()))?;
    if !may_delete(&auth.member, &author_id) {
        return Err(AppError::Forbidden(
            "Only its author or an owner can delete a comment".into(),
        ));
    }

    sqlx::query("DELETE FROM comments WHERE id = ?")
        .bind(&comment_id)
        .execute(&state.db)
        .await?;

    reactions_to(&state, &auth, &moment_id).await
}

fn may_delete(member: &MemberRow, comment_author_id: &str) -> bool {
    member.id == comment_author_id || member.role == "owner"
}

async fn poster_of(state: &AppState, moment_id: &str) -> Result<String, AppError> {
    sqlx::query_scalar("SELECT author_id FROM moments WHERE id = ?")
        .bind(moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))
}

/// News in the app only: LINE messages are limited per month.
async fn add_news(
    state: &AppState,
    db: &mut SqliteConnection,
    kind: &str,
    moment_id: &str,
    from: &AuthMember,
    to: &str,
    comment_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO notifications (id, kind, moment_id, author_id, recipient_id, comment_id, target_label, media_label, thumbnail_url, created_at)
         SELECT ?, ?, id, ?, ?, ?, '', CASE media_type WHEN 'video' THEN '動画' ELSE '写真' END, ?, ?
         FROM moments WHERE id = ?",
    )
    .bind(format!("n-{}", Uuid::new_v4().simple()))
    .bind(kind)
    .bind(&from.member.id)
    .bind(to)
    .bind(comment_id)
    .bind(format!(
        "{}/api/media/{moment_id}?variant=thumb",
        state.config.api_base_url
    ))
    .bind(Utc::now().timestamp())
    .bind(moment_id)
    .execute(db)
    .await?;
    Ok(())
}

async fn delete_heart_news(db: &mut SqliteConnection, moment_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM notifications WHERE moment_id = ? AND kind = 'hearts'")
        .bind(moment_id)
        .execute(db)
        .await?;
    Ok(())
}

async fn reactions_to(
    state: &AppState,
    auth: &AuthMember,
    moment_id: &str,
) -> Result<Json<ReactionsDto>, AppError> {
    let mut found = load_reactions(state, &auth.member, &[moment_id]).await?;
    Ok(Json(found.remove(moment_id).unwrap_or_default()))
}

async fn load_reactions(
    state: &AppState,
    me: &MemberRow,
    moment_ids: &[&str],
) -> Result<HashMap<String, ReactionsDto>, AppError> {
    let mut found: HashMap<String, ReactionsDto> = moment_ids
        .iter()
        .map(|id| (id.to_string(), ReactionsDto::default()))
        .collect();
    let ids_json = serde_json::json!(moment_ids).to_string();

    let hearts: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT h.moment_id, h.member_id, m.short_name
         FROM hearts h
         JOIN members m ON m.id = h.member_id
         WHERE h.moment_id IN (SELECT value FROM json_each(?))
         ORDER BY h.created_at ASC, h.rowid ASC",
    )
    .bind(&ids_json)
    .fetch_all(&state.db)
    .await?;
    for (moment_id, member_id, name) in hearts {
        let reactions = found.entry(moment_id).or_default();
        if member_id == me.id {
            reactions.hearted = true;
        } else {
            reactions.heart_names.push(name);
        }
    }

    let comments: Vec<CommentRow> = sqlx::query_as(
        "SELECT c.id, c.moment_id, c.member_id, m.short_name, m.avatar_url, c.body, c.created_at
         FROM comments c
         JOIN members m ON m.id = c.member_id
         WHERE c.moment_id IN (SELECT value FROM json_each(?))
         ORDER BY c.created_at ASC, c.rowid ASC",
    )
    .bind(&ids_json)
    .fetch_all(&state.db)
    .await?;
    for row in comments {
        let can_delete = may_delete(me, &row.member_id);
        found
            .entry(row.moment_id)
            .or_default()
            .comments
            .push(CommentDto {
                id: row.id,
                author_name: row.short_name,
                author_avatar: row.avatar_url,
                body: row.body,
                can_delete,
                created_at: row.created_at,
            });
    }

    Ok(found)
}
