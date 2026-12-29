//! Telling the family about new photos: one message for everything posted together, because LINE
//! counts every message to every person against a monthly limit.

use axum::{Json, extract::State};
use chrono::Utc;
use serde::Deserialize;
use sqlx::QueryBuilder;

use crate::{
    auth::session::AuthMember,
    db::{self, MomentRow},
    error::AppError,
    state::AppState,
};

use super::moments::{Announcement, create_and_dispatch_notifications};

/// A page sends at most this many files at once (MAX_BATCH in src/upload/queue.ts).
const MAX_MOMENTS: usize = 100;
/// A page that was closed too early announces its posts when it is opened again, but old photos
/// are no news.
const MAX_AGE_SECS: i64 = 24 * 3600;

#[derive(Debug, Deserialize)]
pub struct AnnounceRequest {
    /// In the order they were picked. The first one is shown and linked.
    pub moment_ids: Vec<String>,
}

pub async fn announce_moments(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(req): Json<AnnounceRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    if req.moment_ids.len() > MAX_MOMENTS {
        return Err(AppError::BadRequest(format!(
            "一度にお知らせできるのは{MAX_MOMENTS}件までです。"
        )));
    }
    let announced = announce(&state, &auth, &req.moment_ids).await?;
    Ok(Json(
        serde_json::json!({ "ok": true, "announced": announced }),
    ))
}

/// Sends one notification for all of these moments. False when there was nothing to tell, or it
/// was told before.
pub async fn announce(
    state: &AppState,
    auth: &AuthMember,
    moment_ids: &[String],
) -> Result<bool, AppError> {
    if moment_ids.is_empty() {
        return Ok(false);
    }
    let mut query = QueryBuilder::new("SELECT * FROM moments WHERE author_id = ");
    query.push_bind(&auth.member.id);
    query.push(" AND created_at > ");
    query.push_bind(Utc::now().timestamp() - MAX_AGE_SECS);
    query.push(" AND id IN (");
    let mut ids = query.separated(", ");
    for id in moment_ids {
        ids.push_bind(id);
    }
    query.push(")");
    let mut moments: Vec<MomentRow> = query.build_query_as().fetch_all(&state.db).await?;
    moments.sort_by_key(|m| moment_ids.iter().position(|id| *id == m.id));
    let Some(first) = moments.first() else {
        return Ok(false);
    };

    let same_caption = moments.iter().all(|m| m.caption == first.caption);
    let announcement = Announcement {
        moment_id: first.id.clone(),
        target_label: people_label(state, &moments).await?,
        media_label: media_label(&moments),
        is_video: moments.iter().all(|m| m.media_type == "video"),
        caption: if same_caption {
            first.caption.clone()
        } else {
            "それぞれのコメントはアルバムで見られます。".into()
        },
    };
    create_and_dispatch_notifications(state, auth, announcement).await
}

/// Everyone in any of the photos, in the order of the family list.
async fn people_label(state: &AppState, moments: &[MomentRow]) -> Result<String, AppError> {
    let mut query =
        QueryBuilder::new("SELECT DISTINCT member_id FROM moment_people WHERE moment_id IN (");
    let mut ids = query.separated(", ");
    for moment in moments {
        ids.push_bind(&moment.id);
    }
    query.push(")");
    let tagged: Vec<String> = query.build_query_scalar().fetch_all(&state.db).await?;
    let names: Vec<String> = db::list_members(&state.db)
        .await?
        .into_iter()
        .filter(|m| tagged.contains(&m.id))
        .map(|m| m.short_name)
        .collect();
    Ok(names.join("と"))
}

fn media_label(moments: &[MomentRow]) -> String {
    let videos = moments.iter().filter(|m| m.media_type == "video").count();
    let photos = moments.len() - videos;
    match (photos, videos) {
        (1, 0) => "写真".into(),
        (0, 1) => {
            let secs = moments[0].duration_sec.unwrap_or(0).max(0);
            format!("動画（{}:{:02}）", secs / 60, secs % 60)
        }
        (_, 0) => format!("写真{photos}枚"),
        (0, _) => format!("動画{videos}本"),
        _ => format!("写真{photos}枚と動画{videos}本"),
    }
}
