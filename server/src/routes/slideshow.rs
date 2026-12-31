//! What the digital photo frame plays: every photo and video in the album, short enough to send
//! in one answer. The browser picks the person, the year and the order, so changing them needs no
//! request.

use std::collections::HashMap;

use axum::{Json, extract::State};
use serde::Serialize;
use sqlx::FromRow;

use crate::{auth::session::AuthMember, error::AppError, state::AppState};

#[derive(Debug, Serialize, FromRow)]
pub struct SlideshowItem {
    pub id: String,
    /// Who posted it. Someone who has left the family keeps their name on what they posted.
    pub author_name: String,
    pub author_avatar: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub duration_sec: Option<i64>,
    pub caption: String,
    /// The day in Japan, `YYYY-MM-DD`: a TV's own time zone is often wrong.
    pub day: String,
    /// The time in Japan, `HH:MM`.
    pub time: String,
    /// False when nobody knows the day it was taken, and `day` is only good for sorting.
    pub day_known: bool,
    #[sqlx(skip)]
    pub people: Vec<String>,
    /// Without a preview, `?variant=thumb` has nothing for a video and the whole original for a
    /// photo.
    pub has_thumb: bool,
    /// `?variant=screen` has the photo in the size of a screen.
    pub has_screen: bool,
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
         ORDER BY m.sort_key, m.sort_order, m.id",
    )
    .fetch_all(&state.db)
    .await?;
    for (moment_id, member_id) in tags {
        people.entry(moment_id).or_default().push(member_id);
    }

    let mut items: Vec<SlideshowItem> = sqlx::query_as(
        "SELECT mo.id, m.short_name AS author_name, m.avatar_url AS author_avatar,
                mo.media_type, mo.duration_sec, mo.caption,
                date(mo.captured_at, 'unixepoch', '+9 hours') AS day,
                strftime('%H:%M', mo.captured_at, 'unixepoch', '+9 hours') AS time,
                mo.date_is_guess = 0 AND mo.captured_at != mo.created_at AS day_known,
                mo.thumb_object_key IS NOT NULL AS has_thumb,
                mo.screen_object_key IS NOT NULL AS has_screen
         FROM moments mo
         JOIN members m ON m.id = mo.author_id
         ORDER BY mo.captured_at, mo.created_at, mo.id",
    )
    .fetch_all(&state.db)
    .await?;
    for item in &mut items {
        item.people = people.remove(&item.id).unwrap_or_default();
    }
    Ok(Json(items))
}
