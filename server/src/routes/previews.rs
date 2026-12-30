//! Previews that come after the post. The phone makes the preview of a video while adding it, and
//! sometimes cannot in time. The next one that opens the video in the album makes it then.

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{Path, State},
};
use chrono::{Datelike, Utc};
use uuid::Uuid;

use crate::{
    auth::session::AuthMember,
    db::MomentRow,
    error::AppError,
    state::AppState,
    storage::{UploadHint, ext_from_mime},
};

use super::moments::{MomentDto, hydrate_moments};

/// They are 640 pixels wide: a tenth of this is a lot.
const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;

/// Anyone in the family may, because it is whoever opens the video first. The video itself stays
/// as it is.
pub async fn store_preview(
    State(state): State<AppState>,
    _auth: AuthMember,
    Path(moment_id): Path<String>,
    body: Body,
) -> Result<Json<MomentDto>, AppError> {
    let moment = find(&state, &moment_id).await?;
    if moment.media_type != "video" {
        return Err(AppError::BadRequest(
            "Only videos get a preview later".into(),
        ));
    }
    let picture = to_bytes(body, MAX_PREVIEW_BYTES)
        .await
        .map_err(|e| AppError::BadRequest(format!("Could not read the preview: {e}")))?;
    let mime = picture_mime(&picture)
        .ok_or_else(|| AppError::BadRequest("A preview is a JPEG or WebP picture".into()))?;

    let now = Utc::now();
    let hint = UploadHint {
        object_key: format!(
            "{:04}-{:02}/thumbs/{moment_id}-{}.{}",
            now.year(),
            now.month(),
            Uuid::new_v4().simple(),
            ext_from_mime(mime)
        ),
        mime_type: mime.into(),
        is_thumb: true,
    };
    let size = picture.len() as u64;
    let key = state
        .storage
        .put_object(&hint, Body::from(picture), Some(size))
        .await?;

    // The video may be gone by now, or another phone may have been faster.
    let updated = sqlx::query(
        "UPDATE moments SET thumb_object_key = ?1 WHERE id = ?2 AND thumb_object_key IS ?3",
    )
    .bind(&key)
    .bind(&moment_id)
    .bind(&moment.thumb_object_key)
    .execute(&state.db)
    .await?
    .rows_affected()
        > 0;
    let unused = if updated {
        moment.thumb_object_key
    } else {
        Some(key)
    };
    if let Some(unused) = unused
        && let Err(e) = state.storage.delete_object(&unused).await
    {
        tracing::warn!(error = %e, "could not delete a preview that is not used any more");
    }

    let moment = find(&state, &moment_id).await?;
    let mut hydrated = hydrate_moments(&state, vec![moment]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}

pub(super) async fn find(state: &AppState, moment_id: &str) -> Result<MomentRow, AppError> {
    sqlx::query_as("SELECT * FROM moments WHERE id = ?")
        .bind(moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))
}

pub(super) fn picture_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}
