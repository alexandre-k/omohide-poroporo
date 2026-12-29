use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, State},
};
use axum_extra::extract::cookie::CookieJar;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::{
    auth::{
        line::random_url_safe,
        session::{AuthMember, load_session_from_jar},
    },
    db::{self, MomentRow},
    error::AppError,
    state::AppState,
};

/// How long a link lives unless the request says otherwise.
const DEFAULT_DAYS: i64 = 30;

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
    pub expires_at: i64,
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
    let now = Utc::now().timestamp();
    let expires_at = expiry(now, req.expires_days.unwrap_or(DEFAULT_DAYS).clamp(1, 365));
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
    .bind(now)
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
    pub expires_at: i64,
}

/// The links that still open something: an owner sees everyone's, others their own.
pub async fn list_shares(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Vec<ShareDto>>, AppError> {
    type Row = (String, String, String, String, i64, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.token, s.scope, s.target_ids_json, m.short_name, s.created_at, s.expires_at
         FROM share_links s
         JOIN members m ON m.id = s.created_by
         WHERE s.revoked_at IS NULL AND s.expires_at > ?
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
        .map(|m| (m.id, m.short_name))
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

/// What a link tells. A list of its own, so that nothing added to a moment later on (names,
/// captions, hearts, comments) gets onto the page of a link by itself.
#[derive(Debug, Serialize)]
pub struct SharedMoment {
    #[serde(rename = "type")]
    pub media_type: String,
    pub image_url: String,
    pub media_url: String,
}

#[derive(Debug, Serialize)]
pub struct SharedMoments {
    pub expires_at: i64,
    pub moments: Vec<SharedMoment>,
}

pub async fn resolve_share(
    State(state): State<AppState>,
    jar: CookieJar,
    Path(token): Path<String>,
) -> Result<Json<SharedMoments>, AppError> {
    let link = ShareLink::open(&state, &jar, &token).await?;
    let api = &state.config.api_base_url;
    let moments = link
        .moments(&state)
        .await?
        .into_iter()
        .map(|m| {
            let media_url = format!("{api}/api/media/{}?share={token}", m.id);
            SharedMoment {
                media_type: m.media_type,
                image_url: format!("{media_url}&variant=thumb"),
                media_url,
            }
        })
        .collect();
    Ok(Json(SharedMoments {
        expires_at: link.expires_at,
        moments,
    }))
}

#[derive(sqlx::FromRow)]
struct ShareRow {
    scope: String,
    target_ids_json: String,
    expires_at: i64,
    revoked_at: Option<i64>,
}

/// A link that is still good.
pub struct ShareLink {
    scope: String,
    targets: Vec<String>,
    expires_at: i64,
}

impl ShareLink {
    /// Opens only for people who joined the album. The page tells its visitor what to do by the
    /// status: log in (401), join (403), or read that the link has ended (404, 410). An ended link
    /// says so before it asks anyone to log in.
    pub async fn open(state: &AppState, jar: &CookieJar, token: &str) -> Result<Self, AppError> {
        let row: ShareRow = sqlx::query_as("SELECT * FROM share_links WHERE token = ?")
            .bind(token)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("このリンクは見つかりません。".into()))?;
        if row.revoked_at.is_some() {
            return Err(AppError::Gone("このリンクの共有は終わりました。".into()));
        }
        if row.expires_at < Utc::now().timestamp() {
            return Err(AppError::Gone("このリンクの期限が切れました。".into()));
        }
        let session = load_session_from_jar(state, jar)
            .await?
            .ok_or_else(|| AppError::Unauthorized("LINEでログインしてください。".into()))?;
        if session.member.is_none() {
            return Err(AppError::Forbidden(
                "この写真は、アルバムに参加している家族だけが見られます。".into(),
            ));
        }
        Ok(Self {
            scope: row.scope,
            targets: serde_json::from_str(&row.target_ids_json).unwrap_or_default(),
            expires_at: row.expires_at,
        })
    }

    /// An album link follows the album: photos added later are in it, too.
    async fn moments(&self, state: &AppState) -> Result<Vec<MomentRow>, AppError> {
        if self.scope == "album" {
            return Ok(sqlx::query_as(
                "SELECT m.* FROM moments m
                 JOIN moment_people mp ON mp.moment_id = m.id
                 WHERE mp.member_id = ?
                 ORDER BY m.captured_at DESC, m.rowid DESC",
            )
            .bind(self.targets.first())
            .fetch_all(&state.db)
            .await?);
        }
        let mut moments = Vec::new();
        for id in &self.targets {
            moments.extend(
                sqlx::query_as("SELECT * FROM moments WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&state.db)
                    .await?,
            );
        }
        Ok(moments)
    }

    pub async fn covers(&self, state: &AppState, moment_id: &str) -> Result<bool, AppError> {
        if self.scope != "album" {
            return Ok(self.targets.iter().any(|id| id == moment_id));
        }
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM moment_people WHERE moment_id = ? AND member_id = ?)",
        )
        .bind(moment_id)
        .bind(self.targets.first())
        .fetch_one(&state.db)
        .await?)
    }
}

/// The end of the day in Japan, `days` after `from`: a link "until January 28" works all that day.
fn expiry(from: i64, days: i64) -> i64 {
    const DAY: i64 = 24 * 60 * 60;
    const JAPAN: i64 = 9 * 60 * 60;
    ((from + JAPAN) / DAY + days + 1) * DAY - JAPAN - 1
}
