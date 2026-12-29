use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{line::random_url_safe, session::AuthMember},
    db::{self, MomentRow},
    error::AppError,
    state::AppState,
};

use super::moments::hydrate_moments;

#[derive(Debug, Deserialize)]
pub struct CreateShareRequest {
    pub scope: String, // "album" | "moment" | "bundle"
    pub target_ids: Vec<String>,
    pub expires_days: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CreateShareResponse {
    pub token: String,
    pub url: String,
    pub expires_at: Option<i64>,
}

pub async fn create_share(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(req): Json<CreateShareRequest>,
) -> Result<Json<CreateShareResponse>, AppError> {
    if !matches!(req.scope.as_str(), "album" | "moment" | "bundle") {
        return Err(AppError::BadRequest("Invalid share scope".into()));
    }
    if req.target_ids.is_empty() || req.target_ids.len() > 5 {
        return Err(AppError::BadRequest(
            "target_ids must contain 1 to 5 items".into(),
        ));
    }

    let token = random_url_safe(18);
    let now = Utc::now();
    let expires_at = req
        .expires_days
        .map(|d| (now + Duration::days(d.clamp(1, 365))).timestamp());
    let targets_json = serde_json::to_string(&req.target_ids)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("serialize share targets: {e}")))?;

    sqlx::query(
        "INSERT INTO share_links (token, scope, target_ids_json, created_by, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(&req.scope)
    .bind(&targets_json)
    .bind(&auth.member.id)
    .bind(expires_at)
    .bind(now.timestamp())
    .execute(&state.db)
    .await?;

    Ok(Json(CreateShareResponse {
        url: format!("{}/?share={token}", state.config.frontend_origin),
        token,
        expires_at,
    }))
}

#[derive(Debug, Serialize)]
pub struct ShareDto {
    pub token: String,
    pub scope: String,
    /// Whose album it opens, for the scope "album".
    pub album_name: Option<String>,
    /// How many of the shared photos are still there, for the other scopes.
    pub item_count: usize,
    pub created_by_name: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
}

/// The links that still open something: an owner sees everyone's, others their own.
pub async fn list_shares(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Vec<ShareDto>>, AppError> {
    type Row = (String, String, String, String, i64, Option<i64>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.token, s.scope, s.target_ids_json, m.full_name, s.created_at, s.expires_at
         FROM share_links s
         JOIN members m ON m.id = s.created_by
         WHERE s.revoked_at IS NULL AND (s.expires_at IS NULL OR s.expires_at > ?)
           AND (? OR s.created_by = ?)
         ORDER BY s.created_at DESC",
    )
    .bind(Utc::now().timestamp())
    .bind(auth.member.role == "owner")
    .bind(&auth.member.id)
    .fetch_all(&state.db)
    .await?;

    let names: HashMap<String, String> = db::list_members_with_retired(&state.db)
        .await?
        .into_iter()
        .map(|m| (m.id, m.full_name))
        .collect();
    let moments: HashSet<String> = sqlx::query_scalar("SELECT id FROM moments")
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .collect();

    let mut shares = Vec::with_capacity(rows.len());
    for (token, scope, target_ids_json, created_by_name, created_at, expires_at) in rows {
        let targets: Vec<String> = serde_json::from_str(&target_ids_json).unwrap_or_default();
        let is_album = scope == "album";
        let album_name = targets.first().filter(|_| is_album);
        let album_name = album_name.and_then(|id| names.get(id).cloned());
        let item_count = targets.iter().filter(|id| moments.contains(*id)).count();
        if album_name.is_none() && item_count == 0 {
            continue;
        }
        shares.push(ShareDto {
            token,
            scope,
            album_name,
            item_count,
            created_by_name,
            created_at,
            expires_at,
        });
    }
    Ok(Json(shares))
}

pub async fn resolve_share(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let row: Option<(String, String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT scope, target_ids_json, expires_at, revoked_at FROM share_links WHERE token = ?",
    )
    .bind(&token)
    .fetch_optional(&state.db)
    .await?;

    let (scope, target_ids_json, expires_at, revoked_at) =
        row.ok_or_else(|| AppError::NotFound("Share link not found".into()))?;

    if revoked_at.is_some() {
        return Err(AppError::Forbidden("Share link revoked".into()));
    }
    if let Some(exp) = expires_at
        && exp < Utc::now().timestamp()
    {
        return Err(AppError::Forbidden("Share link expired".into()));
    }

    let targets: Vec<String> = serde_json::from_str(&target_ids_json).unwrap_or_default();
    let rows = match scope.as_str() {
        "album" => {
            if let Some(member_id) = targets.first() {
                sqlx::query_as::<_, MomentRow>(
                    "SELECT m.* FROM moments m
                     JOIN moment_people mp ON mp.moment_id = m.id
                     WHERE mp.member_id = ?
                     ORDER BY m.created_at DESC",
                )
                .bind(member_id)
                .fetch_all(&state.db)
                .await?
            } else {
                Vec::new()
            }
        }
        "moment" | "bundle" => {
            let mut list = Vec::new();
            for id in &targets {
                if let Some(row) =
                    sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
                        .bind(id)
                        .fetch_optional(&state.db)
                        .await?
                {
                    list.push(row);
                }
            }
            list
        }
        _ => Vec::new(),
    };

    let mut moments = hydrate_moments(&state, rows).await?;
    for m in &mut moments {
        m.image_url = format!("{}&share={token}", m.image_url);
        m.media_url = format!("{}?share={token}", m.media_url);
        // The link shares photos, not who is in the family.
        m.author_id.clear();
        m.author_name.clear();
        m.author_avatar.clear();
        m.people.clear();
    }

    Ok(Json(serde_json::json!({
        "scope": scope,
        "moments": moments,
    })))
}
