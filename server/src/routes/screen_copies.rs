//! Photos in the size of a screen. An original has several times the pixels that a phone can show,
//! and all of it would come from storage through this server each time someone looks at it. A
//! family phone makes the copy: the one that posts the photo, or the next one that opens it.

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{Path, State},
};
use chrono::{Datelike, Utc};

use crate::{
    auth::session::AuthMember,
    error::AppError,
    state::AppState,
    storage::{UploadHint, ext_from_mime},
};

use super::{
    moments::{MomentDto, hydrate_moments},
    previews::{find, picture_mime},
};

/// They are 2048 pixels long (src/utils/screenCopy.ts): usually about a tenth of this.
const MAX_BYTES: usize = 6 * 1024 * 1024;

/// The first one stays. The photo never changes, so another copy would be no better.
pub async fn store_screen_copy(
    State(state): State<AppState>,
    _auth: AuthMember,
    Path(moment_id): Path<String>,
    body: Body,
) -> Result<Json<MomentDto>, AppError> {
    let moment = find(&state, &moment_id).await?;
    if moment.media_type != "photo" {
        return Err(AppError::BadRequest(
            "Only photos get a copy for the screen".into(),
        ));
    }
    let picture = to_bytes(body, MAX_BYTES)
        .await
        .map_err(|e| AppError::BadRequest(format!("Could not read the copy: {e}")))?;
    let mime = picture_mime(&picture)
        .ok_or_else(|| AppError::BadRequest("A copy is a JPEG or WebP picture".into()))?;

    if moment.screen_object_key.is_none() {
        let now = Utc::now();
        let hint = UploadHint {
            object_key: format!(
                "{:04}-{:02}/screens/{moment_id}-{}.{}",
                now.year(),
                now.month(),
                uuid::Uuid::new_v4().simple(),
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
        // The photo may be gone by now, or another phone may have been faster.
        let used = sqlx::query(
            "UPDATE moments SET screen_object_key = ? WHERE id = ? AND screen_object_key IS NULL",
        )
        .bind(&key)
        .bind(&moment_id)
        .execute(&state.db)
        .await?
        .rows_affected();
        if used == 0
            && let Err(e) = state.storage.delete_object(&key).await
        {
            tracing::warn!(error = %e, "could not delete a copy that is not used");
        }
    }

    let moment = find(&state, &moment_id).await?;
    let mut hydrated = hydrate_moments(&state, vec![moment]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}
