//! How full the family's storage is, for owners: they are the ones who pay for more of it.

use axum::{Json, extract::State};
use serde_json::{Value, json};

use crate::{auth::session::AuthMember, db, error::AppError, problems::DRIVE_LOW, state::AppState};

/// `available` is false with a storage service that never fills up, like S3.
pub async fn get_space(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Value>, AppError> {
    if auth.member.role != "owner" {
        return Err(AppError::Forbidden("Only an owner can do this".into()));
    }
    let Some(quota) = state.storage.quota().await? else {
        return Ok(Json(json!({ "available": false })));
    };
    let album = db::posted_bytes(&state.db, state.storage.backend_kind().as_str()).await?;
    Ok(Json(json!({
        "available": true,
        "limit": quota.limit,
        "used": quota.used,
        "trash": quota.trash,
        "album": album,
        // When the owners are warned, too.
        "low": quota.free().is_some_and(|free| free < DRIVE_LOW),
    })))
}
