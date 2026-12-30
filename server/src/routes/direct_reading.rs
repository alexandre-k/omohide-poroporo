//! For family devices that load encrypted photos and videos from Google Drive themselves
//! (src/direct/). Everything here stays optional: without an answer from here, a device loads the
//! same file through `media`.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqlitePool;

use crate::{
    auth::session::AuthMember,
    db::{MemberRow, MomentRow},
    error::AppError,
    state::AppState,
    storage::{self, DirectRead, DirectReads},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum AllowedFor {
    Off,
    /// To try it out.
    Owners,
    Everyone,
}

impl AllowedFor {
    async fn read(db: &SqlitePool) -> Result<Self, AppError> {
        Ok(sqlx::query_scalar("SELECT allowed_for FROM direct_reading")
            .fetch_one(db)
            .await?)
    }

    fn includes(self, member: &MemberRow) -> bool {
        match self {
            AllowedFor::Off => false,
            AllowedFor::Owners => member.role == "owner",
            AllowedFor::Everyone => true,
        }
    }
}

/// Whether this person's devices should try.
pub async fn is_for(state: &AppState, member: &MemberRow) -> Result<bool, AppError> {
    Ok(state.storage.direct_reads().is_some()
        && AllowedFor::read(&state.db).await?.includes(member))
}

/// What the album shows. Anything else, which a page could take for a document or a script, goes
/// the usual way.
fn is_shown(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg"
            | "image/png"
            | "image/webp"
            | "image/heic"
            | "image/heif"
            | "image/gif"
            | "image/avif"
            | "video/mp4"
            | "video/quicktime"
            | "video/webm"
    )
}

/// Ask again after this many seconds.
const SOON: u32 = 3;
const LATER: u32 = 300;

/// Where the original of a post is in Drive and what opens it: that one file and no other.
pub async fn open_original(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
) -> Result<Response, AppError> {
    let moment: MomentRow = sqlx::query_as("SELECT * FROM moments WHERE id = ?")
        .bind(&moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))?;

    let mut read = DirectRead::No;
    if is_for(&state, &auth.member).await?
        && moment.storage_backend == state.storage.backend_kind().as_str()
        && let Some(direct) = state.storage.direct_reads()
    {
        read = direct.open(&moment.object_key).await?;
    }
    let answer = match read {
        DirectRead::Yes(file) if is_shown(&file.mime_type) => {
            let name = storage::file_name(moment.captured_at, &moment.id, &file.mime_type);
            json!({ "file": file, "name": name })
        }
        DirectRead::NotYet => {
            let storage = state.storage.clone();
            tokio::spawn(async move {
                if let Some(direct) = storage.direct_reads()
                    && let Err(e) = direct.make_viewable(&moment.object_key).await
                {
                    tracing::warn!(error = %e, "a file goes on through the server");
                }
            });
            json!({ "file": null, "again_in": SOON })
        }
        _ => json!({ "file": null, "again_in": LATER }),
    };
    let mut response = Json(answer).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn for_owners<'a>(
    state: &'a AppState,
    auth: &AuthMember,
) -> Result<Option<&'a dyn DirectReads>, AppError> {
    if auth.member.role != "owner" {
        return Err(AppError::Forbidden("Only an owner can do this".into()));
    }
    Ok(state.storage.direct_reads())
}

/// `available` is false until the server has the key of the view-only account.
pub async fn get_setting(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Value>, AppError> {
    let Some(direct) = for_owners(&state, &auth)? else {
        return Ok(Json(json!({ "available": false })));
    };
    answer(&state, direct).await
}

#[derive(Debug, Deserialize)]
pub struct Change {
    pub allowed_for: AllowedFor,
}

pub async fn change_setting(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(change): Json<Change>,
) -> Result<Json<Value>, AppError> {
    let direct = for_owners(&state, &auth)?
        .ok_or_else(|| AppError::BadRequest("GDRIVE_VIEWER_KEY is not set".into()))?;
    if change.allowed_for != AllowedFor::Off && direct.is_ready().await? {
        // Better a plain no here than devices that try in vain.
        direct.try_out().await?;
    }
    sqlx::query("UPDATE direct_reading SET allowed_for = ?")
        .bind(change.allowed_for)
        .execute(&state.db)
        .await?;
    tracing::info!(allowed_for = ?change.allowed_for, "an owner changed the direct reading");
    answer(&state, direct).await
}

async fn answer(state: &AppState, direct: &dyn DirectReads) -> Result<Json<Value>, AppError> {
    Ok(Json(json!({
        "available": true,
        "allowed_for": AllowedFor::read(&state.db).await?,
        // False: photos or videos are left that are not encrypted.
        "ready": direct.is_ready().await?,
    })))
}
