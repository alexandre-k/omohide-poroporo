//! Which of the picked files the album already has.
//!
//! The server never sees the files, so it works with what is known about them. The same size is
//! only a hint: the page then compares the MD5 that the storage service has for the stored file
//! with that of its own. A phone may convert a video each time it is picked, which changes every
//! byte, so posts from the same second are named too, for a person to judge.

use std::collections::HashMap;

use axum::{Json, extract::State};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};

use crate::{auth::session::AuthMember, error::AppError, state::AppState};

/// As many as a page sends at once (MAX_BATCH in src/upload/queue.ts).
const MAX_FILES: usize = 100;
const MAX_MATCHES: i64 = 5;
const LOOKUPS_AT_ONCE: usize = 8;

#[derive(Debug, Deserialize)]
pub struct DuplicatesRequest {
    pub files: Vec<PickedFile>,
}

#[derive(Debug, Deserialize)]
pub struct PickedFile {
    pub size_bytes: i64,
    pub media_type: String,
    /// Only when the camera wrote it.
    pub captured_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct DuplicatesResponse {
    /// In the order of the request.
    pub files: Vec<Matches>,
}

#[derive(Debug, Serialize)]
pub struct Matches {
    pub same_size: Vec<SameSize>,
    pub same_time: Vec<SameTime>,
}

#[derive(Debug, Serialize)]
pub struct SameSize {
    pub image_url: String,
    pub md5: String,
}

#[derive(Debug, Serialize)]
pub struct SameTime {
    pub image_url: String,
    pub duration_sec: Option<i64>,
}

pub async fn find_duplicates(
    State(state): State<AppState>,
    _auth: AuthMember,
    Json(req): Json<DuplicatesRequest>,
) -> Result<Json<DuplicatesResponse>, AppError> {
    if req.files.len() > MAX_FILES {
        return Err(AppError::BadRequest(format!(
            "一度に調べられるのは{MAX_FILES}件までです。"
        )));
    }
    let image_url = |id: &str| {
        let api = &state.config.api_base_url;
        format!("{api}/api/media/{id}?variant=thumb")
    };

    let mut found = Vec::with_capacity(req.files.len());
    for file in &req.files {
        let same_size: Vec<(String, String)> = sqlx::query_as(
            "SELECT m.id, m.object_key FROM moments m
             JOIN uploads u ON u.object_key = m.object_key
             WHERE u.size_bytes = ? AND u.size_bytes > 0 LIMIT ?",
        )
        .bind(file.size_bytes)
        .bind(MAX_MATCHES)
        .fetch_all(&state.db)
        .await?;
        let same_time: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT id, duration_sec FROM moments
             WHERE captured_at = ? AND media_type = ? LIMIT ?",
        )
        .bind(file.captured_at)
        .bind(&file.media_type)
        .bind(MAX_MATCHES)
        .fetch_all(&state.db)
        .await?;
        found.push((same_size, same_time));
    }

    let keys: std::collections::HashSet<String> = found
        .iter()
        .flat_map(|(same_size, _)| same_size.iter().map(|(_, key)| key.clone()))
        .collect();
    let md5s: HashMap<String, String> = stream::iter(keys)
        .map(|key| async {
            match state.storage.stored_md5(&key).await {
                Ok(md5) => md5.map(|md5| (key, md5)),
                Err(e) => {
                    tracing::warn!(error = %e, "could not compare a picked file with a stored one");
                    None
                }
            }
        })
        .buffer_unordered(LOOKUPS_AT_ONCE)
        .filter_map(|found| async { found })
        .collect()
        .await;

    let files = found
        .into_iter()
        .map(|(same_size, same_time)| Matches {
            same_size: same_size
                .into_iter()
                .filter_map(|(id, key)| {
                    Some(SameSize {
                        image_url: image_url(&id),
                        md5: md5s.get(&key)?.clone(),
                    })
                })
                .collect(),
            same_time: same_time
                .into_iter()
                .map(|(id, duration_sec)| SameTime {
                    image_url: image_url(&id),
                    duration_sec,
                })
                .collect(),
        })
        .collect();
    Ok(Json(DuplicatesResponse { files }))
}
