//! The encryption of what the album keeps in Google Drive, for owners.

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{auth::session::AuthMember, error::AppError, state::AppState, storage::FileEncryption};

#[derive(Debug, Deserialize)]
pub struct EncryptionChange {
    /// Turned on, older files are encrypted too, in the background.
    pub enabled: Option<bool>,
    /// While it is off: turn encrypted files back into ordinary ones, or stop doing so.
    pub converting: Option<bool>,
}

fn for_owners<'a>(
    state: &'a AppState,
    auth: &AuthMember,
) -> Result<Option<&'a dyn FileEncryption>, AppError> {
    if auth.member.role != "owner" {
        return Err(AppError::Forbidden("Only an owner can do this".into()));
    }
    Ok(state.storage.encryption())
}

/// `available` is false until the server has a key.
pub async fn get_encryption(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Value>, AppError> {
    let Some(encryption) = for_owners(&state, &auth)? else {
        return Ok(Json(json!({ "available": false })));
    };
    answer(encryption).await
}

pub async fn update_encryption(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(change): Json<EncryptionChange>,
) -> Result<Json<Value>, AppError> {
    let encryption = for_owners(&state, &auth)?
        .ok_or_else(|| AppError::BadRequest("DRIVE_ENCRYPTION_KEY is not set".into()))?;
    if let Some(enabled) = change.enabled {
        encryption.set_enabled(enabled).await?;
        tracing::info!(enabled, "an owner changed the encryption");
    }
    if let Some(converting) = change.converting {
        encryption.set_converting(converting).await?;
    }
    answer(encryption).await
}

async fn answer(encryption: &dyn FileEncryption) -> Result<Json<Value>, AppError> {
    let mut status = serde_json::to_value(encryption.status().await?)
        .map_err(|e| AppError::Internal(e.into()))?;
    status["available"] = true.into();
    Ok(Json(status))
}
