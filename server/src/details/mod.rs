//! Reads from each photo and video when, where and with what it was taken, also from those that
//! were in the album before. Nobody outside is asked: the place names are part of this program.

mod photo;
mod place;
#[cfg(test)]
mod tests;
mod video;

use std::time::Duration;

use chrono::Utc;

use crate::{error::AppError, state::AppState};

/// Goes up when the reader learns something new, so that every file is read again.
const VERSION: i64 = 1;
const RETRY: Duration = Duration::from_secs(10 * 60);
/// After this many files in a row that cannot be read, the storage service is probably away.
const MAX_FAILED_IN_A_ROW: usize = 10;
/// 1990-01-01. A camera without a set clock writes a date from before.
const EARLIEST: i64 = 631_152_000;

/// What a file says about itself.
#[derive(Debug, Default, PartialEq)]
struct Details {
    /// Unix time in seconds.
    taken_at: Option<i64>,
    position: Option<Position>,
    camera: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Position {
    latitude: f64,
    longitude: f64,
}

impl Position {
    /// None: impossible, or 0/0 as phones write when they do not know.
    fn new(latitude: f64, longitude: f64) -> Option<Self> {
        let possible = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
        let known = latitude != 0.0 || longitude != 0.0;
        (possible && known).then_some(Self {
            latitude,
            longitude,
        })
    }
}

/// Reads what is new at the start, after each post, and every now and then what failed before.
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        loop {
            if let Err(e) = read_new_files(&state).await {
                tracing::warn!(error = %e, "could not read when and where photos were taken");
            }
            tokio::select! {
                _ = state.new_files.notified() => {}
                _ = tokio::time::sleep(RETRY) => {}
            }
        }
    });
}

#[derive(sqlx::FromRow)]
struct Unread {
    id: String,
    object_key: String,
    mime_type: String,
    media_type: String,
}

async fn read_new_files(state: &AppState) -> Result<(), AppError> {
    let unread: Vec<Unread> = sqlx::query_as(
        "SELECT id, object_key, mime_type, media_type FROM moments
         WHERE details_version < ? ORDER BY created_at DESC",
    )
    .bind(VERSION)
    .fetch_all(&state.db)
    .await?;

    let mut failed_in_a_row = 0;
    let mut dates_changed = false;
    for file in unread {
        let details = if file.media_type == "video" {
            video::read(state, &file.object_key).await
        } else {
            photo::read(state, &file.object_key, &file.mime_type).await
        };
        match details {
            Ok(details) => {
                failed_in_a_row = 0;
                dates_changed |= save(state, &file.id, details).await?;
            }
            Err(e) => {
                tracing::warn!(error = %e, moment = file.id, "could not read a photo's details");
                failed_in_a_row += 1;
                if failed_in_a_row == MAX_FAILED_IN_A_ROW {
                    break;
                }
            }
        }
    }
    if dates_changed {
        // Drive files them by month.
        state.album_sync.notify_one();
    }
    Ok(())
}

/// True when the photo got another date. One that the phone read or a person set stays.
async fn save(state: &AppState, moment_id: &str, details: Details) -> Result<bool, AppError> {
    let Details {
        taken_at,
        position,
        camera,
    } = details;
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE moments SET place = ?, latitude = ?, longitude = ?, camera = ?, details_version = ?
         WHERE id = ?",
    )
    .bind(position.and_then(place::name))
    .bind(position.map(|p| (p.latitude * 100.0).round() / 100.0))
    .bind(position.map(|p| (p.longitude * 100.0).round() / 100.0))
    .bind(camera)
    .bind(VERSION)
    .bind(moment_id)
    .execute(&mut *tx)
    .await?;
    let believable = EARLIEST..=Utc::now().timestamp() + 24 * 3600;
    let mut dated = 0;
    if let Some(taken_at) = taken_at.filter(|at| believable.contains(at)) {
        dated = sqlx::query(
            "UPDATE moments SET captured_at = ?, date_is_guess = 0
             WHERE id = ? AND (date_is_guess = 1 OR captured_at = created_at)",
        )
        .bind(taken_at)
        .bind(moment_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    tx.commit().await?;
    Ok(dated > 0)
}

/// The time where the camera was. Cameras often leave out the time zone. The family lives in
/// Japan.
fn unix_time(local: &str, format: &str, zone: Option<&str>) -> Option<i64> {
    let zone = zone.unwrap_or("+09:00");
    chrono::DateTime::parse_from_str(&format!("{local} {zone}"), &format!("{format} %z"))
        .ok()
        .map(|at| at.timestamp())
}
