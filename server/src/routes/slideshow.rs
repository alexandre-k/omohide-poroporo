//! What the full-screen slideshow plays: every photo and video in the album, short enough to send
//! in one answer. The browser picks the person and the year, so changing either needs no request.

use std::collections::HashMap;

use axum::{Json, extract::State};
use serde::Serialize;
use sqlx::FromRow;

use crate::{auth::session::AuthMember, error::AppError, state::AppState};

#[derive(Debug, Serialize, FromRow)]
pub struct SlideshowItem {
    pub id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub duration_sec: Option<i64>,
    pub caption: String,
    /// The day in Japan, `YYYY-MM-DD`: a TV's own time zone is often wrong.
    pub day: String,
    /// False when nobody knows the day it was taken, and `day` is only good for sorting.
    pub day_known: bool,
    #[sqlx(skip)]
    pub people: Vec<String>,
    /// Without a preview, `?variant=thumb` has nothing for a video and the whole original for a
    /// photo.
    pub has_thumb: bool,
}

/// Oldest first.
pub async fn list_items(
    State(state): State<AppState>,
    _auth: AuthMember,
) -> Result<Json<Vec<SlideshowItem>>, AppError> {
    let mut people: HashMap<String, Vec<String>> = HashMap::new();
    let tags: Vec<(String, String)> = sqlx::query_as(
        "SELECT mp.moment_id, mp.member_id
         FROM moment_people mp
         JOIN members m ON m.id = mp.member_id
         WHERE m.retired = 0
         ORDER BY m.sort_order",
    )
    .fetch_all(&state.db)
    .await?;
    for (moment_id, member_id) in tags {
        people.entry(moment_id).or_default().push(member_id);
    }

    let mut items: Vec<SlideshowItem> = sqlx::query_as(
        "SELECT id, media_type, duration_sec, caption,
                date(captured_at, 'unixepoch', '+9 hours') AS day,
                date_is_guess = 0 AND captured_at != created_at AS day_known,
                thumb_object_key IS NOT NULL AS has_thumb
         FROM moments
         ORDER BY captured_at, created_at, id",
    )
    .fetch_all(&state.db)
    .await?;
    for item in &mut items {
        item.people = people.remove(&item.id).unwrap_or_default();
    }
    Ok(Json(items))
}
