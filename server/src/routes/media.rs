use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;

use crate::{
    auth::session::load_session_from_jar, config::StorageBackendKind, db::MomentRow,
    error::AppError, state::AppState, storage,
};
use axum_extra::extract::cookie::CookieJar;

use super::{file_version::FileVersion, page_safety, shared_media};

/// As the storage providers say it for the files themselves.
const CACHING: &str = "private, max-age=86400";

#[derive(Debug, Deserialize)]
pub struct MediaQuery {
    /// `thumb`: the small preview. `screen`: a photo in the size of a screen.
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
    // A link is for looking, so with a token come the files without their position. The originals
    // are saved from the album.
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
    let smaller = match query.variant.as_deref() {
        Some("thumb") => moment.thumb_object_key.as_deref(),
        Some("screen") => moment.screen_object_key.as_deref(),
        _ => None,
    };
    let (key, mime) = if let Some(key) = smaller {
        (key, "image/webp")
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

    // S3 sends the browser to an address of its own, which handles all this.
    if state.storage.backend_kind() == StorageBackendKind::S3 {
        return state
            .storage
            .read_object_response(key, mime, None, file_name.as_deref())
            .await;
    }
    // An original never changes, also when it gets another key because it was encrypted.
    let version = match smaller {
        Some(key) => FileVersion::new(&["smaller", key]),
        None => FileVersion::new(&["original", &moment.id]),
    };
    if let Some(unchanged) = version.unchanged(&headers, CACHING) {
        return Ok(unchanged);
    }
    let mut response = state
        .storage
        .read_object_response(key, mime, version.range(&headers), file_name.as_deref())
        .await?;
    page_safety::name_type(&mut response);
    version.mark(&mut response);
    Ok(response)
}
