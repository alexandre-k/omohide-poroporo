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

use super::shared_media;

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
    // With a token everyone gets what a visitor gets, the family too. A link is for looking:
    // saving the originals is for the family.
    if let Some(token) = &query.share
        && query.download.is_none()
    {
        let thumb = query.variant.as_deref() == Some("thumb");
        return shared_media::get(&state, &jar, token, &moment_id, thumb, &headers).await;
    }
    let session = load_session_from_jar(&state, &jar).await?;
    if session.and_then(|s| s.member).is_none() {
        return Err(AppError::Unauthorized("Authentication required".into()));
    }

    let moment = sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
        .bind(&moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))?;

    let is_thumb = query.variant.as_deref() == Some("thumb");
    let (key, mime) = if is_thumb && let Some(thumb_key) = &moment.thumb_object_key {
        (thumb_key.as_str(), "image/webp")
    } else if is_thumb && moment.media_type == "video" {
        // The video in place of its preview would be a large download that shows as black.
        return Err(AppError::NotFound("This video has no preview".into()));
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
