use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::Response,
};
use serde::Deserialize;

use crate::{
    auth::session::load_session_from_jar, db::MomentRow, error::AppError, state::AppState, storage,
};
use axum_extra::extract::cookie::CookieJar;

#[derive(Debug, Deserialize)]
pub struct MediaQuery {
    pub variant: Option<String>,
    pub share: Option<String>,
    /// Present: as a file to save instead of something to show.
    pub download: Option<String>,
}

pub async fn get_media(
    State(state): State<AppState>,
    jar: CookieJar,
    headers: HeaderMap,
    Path(moment_id): Path<String>,
    Query(query): Query<MediaQuery>,
) -> Result<Response, AppError> {
    // Allow access either via authenticated family session OR valid share token.
    let session = load_session_from_jar(&state, &jar).await?;
    let authed = session.and_then(|s| s.member).is_some();

    // A link is for looking. Saving the originals is for the family.
    if !authed && query.download.is_some() {
        return Err(AppError::Unauthorized("Authentication required".into()));
    }
    if !authed {
        let token = query
            .share
            .as_deref()
            .ok_or_else(|| AppError::Unauthorized("Authentication required".into()))?;
        verify_share_allows_moment(&state, token, &moment_id).await?;
    }

    let moment = sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
        .bind(&moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))?;

    let is_thumb = query.variant.as_deref() == Some("thumb");
    let (key, mime) = if is_thumb && let Some(thumb_key) = &moment.thumb_object_key {
        (thumb_key.as_str(), "image/webp")
    } else {
        (moment.object_key.as_str(), moment.mime_type.as_str())
    };

    let file_name = query
        .download
        .is_some()
        .then(|| storage::file_name(moment.captured_at, &moment.id, mime));

    let range_header = headers.get(header::RANGE).and_then(|v| v.to_str().ok());

    state
        .storage
        .read_object_response(key, mime, range_header, file_name.as_deref())
        .await
}

async fn verify_share_allows_moment(
    state: &AppState,
    token: &str,
    moment_id: &str,
) -> Result<(), AppError> {
    let row: Option<(String, String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT scope, target_ids_json, expires_at, revoked_at FROM share_links WHERE token = ?",
    )
    .bind(token)
    .fetch_optional(&state.db)
    .await?;

    let (scope, target_ids_json, expires_at, revoked_at) =
        row.ok_or_else(|| AppError::Forbidden("Invalid share link".into()))?;

    if revoked_at.is_some() {
        return Err(AppError::Forbidden("Share link has been revoked".into()));
    }
    if let Some(exp) = expires_at
        && exp < chrono::Utc::now().timestamp()
    {
        return Err(AppError::Forbidden("Share link has expired".into()));
    }

    let targets: Vec<String> = serde_json::from_str(&target_ids_json).unwrap_or_default();
    let allowed = match scope.as_str() {
        "moment" | "bundle" => targets.iter().any(|id| id == moment_id),
        "album" => {
            if let Some(member_id) = targets.first() {
                let exists: Option<(i64,)> = sqlx::query_as(
                    "SELECT 1 FROM moment_people WHERE moment_id = ? AND member_id = ?",
                )
                .bind(moment_id)
                .bind(member_id)
                .fetch_optional(&state.db)
                .await?;
                exists.is_some()
            } else {
                false
            }
        }
        _ => false,
    };

    if !allowed {
        return Err(AppError::Forbidden(
            "Share link does not cover this media".into(),
        ));
    }

    Ok(())
}
