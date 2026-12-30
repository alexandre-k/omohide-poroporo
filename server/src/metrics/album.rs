//! What the database and the disk say about the album. Read in the background, so that nobody who
//! asks for the figures waits for it, and without asking Google or LINE for anything.

use std::{path::Path, time::Duration};

use anyhow::Result;

use crate::{
    problems,
    state::AppState,
    storage::{BackupFound, CheckReport, KeysFound},
};

use super::METRICS;

const REFRESH_EVERY: Duration = Duration::from_secs(60);

pub(super) async fn keep_fresh(state: AppState) {
    loop {
        match refresh(&state).await {
            Ok(()) => METRICS.refreshed.set_now(),
            Err(e) => tracing::warn!(error = format!("{e:#}"), "could not read all figures"),
        }
        tokio::time::sleep(REFRESH_EVERY).await;
    }
}

pub async fn refresh(state: &AppState) -> Result<()> {
    let db = state.db.connect_options();
    let database = db.get_filename();
    let disk = problems::disk_space(database);
    let disk_bytes = &METRICS.disk_bytes;
    disk_bytes.set("free", disk.map(|space| space.free as f64));
    disk_bytes.set("total", disk.map(|space| space.total as f64));
    METRICS.database_bytes.set(size_of(database));

    for (code, is_open) in problems::all_with_state(&state.db).await? {
        METRICS
            .problems
            .set(code, Some(if is_open { 1.0 } else { 0.0 }));
    }

    let (photos, videos): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE media_type = 'photo'),
                COUNT(*) FILTER (WHERE media_type = 'video') FROM moments",
    )
    .fetch_one(&state.db)
    .await?;
    METRICS.posts.set("photo", Some(photos as f64));
    METRICS.posts.set("video", Some(videos as f64));
    let backend = state.storage.backend_kind().as_str();
    let bytes = crate::db::posted_bytes(&state.db, backend).await?;
    METRICS.posts_bytes.set(Some(bytes as f64));
    let people: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM members
         WHERE can_login = 1 AND retired = 0 AND line_user_id IS NOT NULL",
    )
    .fetch_one(&state.db)
    .await?;
    METRICS.people.set(Some(people as f64));

    let Some(encryption) = state.storage.encryption() else {
        METRICS.encryption_on.set(Some(0.0));
        return Ok(());
    };
    let status = encryption.status().await?;
    METRICS
        .encryption_on
        .set(Some(if status.enabled { 1.0 } else { 0.0 }));
    let files = &METRICS.encrypted;
    files.set("encrypted", Some(status.encrypted as f64));
    files.set("waiting", Some(status.left as f64));
    // While a new check runs, the last result is gone.
    let check = encryption
        .check_report()
        .await?
        .filter(|check| check.finished_at.is_some());
    let checked = check.as_ref().and_then(|check| check.finished_at);
    METRICS.encryption_checked.set(checked.map(|at| at as f64));
    METRICS
        .encryption_faults
        .set(check.map(|check| faults(&check) as f64));
    Ok(())
}

fn faults(check: &CheckReport) -> i64 {
    let keys = !matches!(check.keys, None | Some(KeysFound::Ok | KeysFound::NotUsed));
    let backup = !matches!(check.backup, None | Some(BackupFound::Ok));
    check.files.bad + i64::from(keys) + i64::from(backup)
}

/// With SQLite's log, which holds what was written lately.
fn size_of(database: &Path) -> Option<f64> {
    let mut log = database.as_os_str().to_owned();
    log.push("-wal");
    let log = std::fs::metadata(log).map_or(0, |file| file.len());
    Some((std::fs::metadata(database).ok()?.len() + log) as f64)
}
