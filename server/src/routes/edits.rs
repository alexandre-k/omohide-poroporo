//! Changing a post after it is up: its caption, the people in it, and its date.

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use serde::Deserialize;
use sqlx::SqliteConnection;

use crate::{auth::session::AuthMember, db::MomentRow, error::AppError, state::AppState};

use super::moments::{MomentDto, hydrate_moments};

/// 1800-01-01, before there were photos.
const EARLIEST: i64 = -5_364_662_400;

/// What is left out stays as it is.
#[derive(Debug, Deserialize)]
pub struct UpdateMomentRequest {
    pub caption: Option<String>,
    pub people: Option<Vec<String>>,
    pub captured_at: Option<i64>,
}

/// Nobody is notified. In Drive, the file and its shortcuts follow the people and the date.
pub async fn update_moment(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
    Json(req): Json<UpdateMomentRequest>,
) -> Result<Json<MomentDto>, AppError> {
    // The write lock from the start, so that nothing changes between the checks and the writes.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let moment = find_moment(&mut tx, &moment_id).await?;
    if !auth.member.can_change(&moment.author_id) {
        return Err(AppError::Forbidden("Only author or owner can edit".into()));
    }

    if let Some(captured_at) = req.captured_at {
        // A day of slack for clocks and time zones.
        if !(EARLIEST..=Utc::now().timestamp() + 86_400).contains(&captured_at) {
            return Err(AppError::BadRequest("The date is out of range".into()));
        }
        sqlx::query("UPDATE moments SET captured_at = ?, date_is_guess = 0 WHERE id = ?")
            .bind(captured_at)
            .bind(&moment_id)
            .execute(&mut *tx)
            .await?;
    }

    if let Some(caption) = &req.caption {
        let caption = caption.trim();
        sqlx::query("UPDATE moments SET caption = ?, title = ? WHERE id = ?")
            .bind(caption)
            .bind(title_for(caption))
            .bind(&moment_id)
            .execute(&mut *tx)
            .await?;
    }

    if let Some(people) = &req.people {
        // Tags of people who left the family list are not shown, so they are not taken off either.
        sqlx::query(
            "DELETE FROM moment_people WHERE moment_id = ?
             AND member_id IN (SELECT id FROM members WHERE retired = 0)",
        )
        .bind(&moment_id)
        .execute(&mut *tx)
        .await?;
        let mut tagged = 0;
        for person in people {
            tagged += sqlx::query(
                "INSERT OR IGNORE INTO moment_people (moment_id, member_id)
                 SELECT ?, id FROM members WHERE id = ? AND retired = 0",
            )
            .bind(&moment_id)
            .bind(person)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
        if tagged == 0 {
            return Err(AppError::BadRequest("Choose at least one person".into()));
        }
        relabel_notifications(&mut tx, &moment_id).await?;
    }

    let moment = find_moment(&mut tx, &moment_id).await?;
    tx.commit().await?;
    state.album_sync.notify_one();

    let mut hydrated = hydrate_moments(&state, vec![moment]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}

fn title_for(caption: &str) -> String {
    if caption.is_empty() {
        "新しい思い出".to_string()
    } else {
        caption.chars().take(18).collect()
    }
}

pub(super) async fn find_moment(
    tx: &mut SqliteConnection,
    moment_id: &str,
) -> Result<MomentRow, AppError> {
    sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
        .bind(moment_id)
        .fetch_optional(tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))
}

/// The news of a new post names the people in it.
pub(super) async fn relabel_notifications(
    tx: &mut SqliteConnection,
    moment_id: &str,
) -> Result<(), AppError> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT p.short_name FROM moment_people mp
         JOIN members p ON p.id = mp.member_id
         WHERE mp.moment_id = ? AND p.retired = 0
         ORDER BY p.sort_key, p.sort_order, p.id",
    )
    .bind(moment_id)
    .fetch_all(&mut *tx)
    .await?;
    if !names.is_empty() {
        sqlx::query(
            "UPDATE notifications SET target_label = ? WHERE moment_id = ? AND kind = 'added'",
        )
        .bind(names.join("と"))
        .bind(moment_id)
        .execute(tx)
        .await?;
    }
    Ok(())
}
