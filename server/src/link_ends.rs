//! The end of share links. A link lives `SHARE_LINK_MAX_DAYS` at most, counted from the second it
//! was made, and is then deleted. Only the link goes: the photos and albums it showed stay.
//!
//! Opening one checks its end by itself (`ShareLink::open`), so a link stops at its second, not
//! when it is deleted.

use std::time::Duration;

use sqlx::SqlitePool;

use crate::state::AppState;

const EVERY: Duration = Duration::from_secs(600);

/// `max_days` after `made_at`.
pub fn end(made_at: i64, max_days: i64) -> i64 {
    made_at + max_days * 24 * 60 * 60
}

/// Brings links from before to today's longest period. A link never gets longer: it was sent with
/// the end it has. The setting only changes with a start, so once is enough.
pub async fn shorten(pool: &SqlitePool, max_days: i64) -> Result<u64, sqlx::Error> {
    let shortened = sqlx::query(
        "UPDATE share_links SET expires_at = created_at + ?1
         WHERE expires_at IS NULL OR expires_at > created_at + ?1",
    )
    .bind(end(0, max_days))
    .execute(pool)
    .await?;
    Ok(shortened.rows_affected())
}

/// Those that somebody ended by hand go at the same time as they would have anyway. Until then
/// they can say that they were ended.
pub async fn delete_ended(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let deleted = sqlx::query("DELETE FROM share_links WHERE expires_at <= unixepoch()")
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected())
}

/// Before the server answers anyone, so that no link from before opens longer than it may.
pub async fn at_start(pool: &SqlitePool, max_days: i64) -> Result<(), sqlx::Error> {
    let shortened = shorten(pool, max_days).await?;
    let deleted = delete_ended(pool).await?;
    tracing::info!(max_days, shortened, deleted, "share links checked");
    Ok(())
}

pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(EVERY).await;
            match delete_ended(&state.db).await {
                Ok(0) => {}
                Ok(deleted) => tracing::info!(deleted, "ended share links deleted"),
                Err(e) => {
                    tracing::warn!(error = %e, "could not delete ended share links, next try in ten minutes")
                }
            }
        }
    });
}
