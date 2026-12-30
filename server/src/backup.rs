//! A daily copy of the database in the same place as the photos.
//!
//! What is stored decides whether a copy is due, so a restart neither skips a day nor makes a
//! second copy. Nothing here can fail a request: the work runs in its own task, on its own
//! database connections, and an error is logged and tried again an hour later.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, TimeDelta, Utc};
use sqlx::{
    ConnectOptions, Connection, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode},
};

use crate::{error::AppError, metrics::METRICS, state::AppState};

/// Japan has no daylight saving time.
const JST_OFFSET_SECS: i32 = 9 * 3600;
const BACKUP_HOUR: i64 = 3;
/// The newest copies kept, one per day.
const KEEP_DAILY: usize = 30;
/// Months whose first copy is kept as well.
const KEEP_MONTHLY: usize = 12;

const START_DELAY: Duration = Duration::from_secs(60);
const RETRY_DELAY: Duration = Duration::from_secs(3600);
/// A stuck upload must not stop every later backup.
const RUN_TIMEOUT: Duration = Duration::from_secs(1800);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBackup {
    pub id: String,
    pub name: String,
}

/// Where the copies go. Lists and deletes only files the app itself stored as backups.
#[async_trait]
pub trait BackupStore: Send + Sync {
    async fn list_backups(&self) -> Result<Vec<StoredBackup>, AppError>;

    /// Stores the file and returns once what was stored is known to equal it. A copy that fails
    /// the comparison never shows up in `list_backups`.
    async fn save_backup(&self, name: &str, file: &Path) -> Result<(), AppError>;

    async fn delete_backup(&self, backup: &StoredBackup) -> Result<(), AppError>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved { name: String, removed: usize },
    AlreadyStored { name: String },
}

/// Starts the daily backup, if the storage backend can hold one.
pub fn spawn(state: AppState) {
    if state.storage.backup_store().is_none() {
        tracing::warn!("database backup is off: it needs STORAGE_BACKEND=gdrive");
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(START_DELAY).await;
        let mut done = None;
        loop {
            let day = backup_day(Utc::now());
            if done != Some(day) && run_and_log(&state, day).await {
                done = Some(day);
            }
            let wait = next_backup_time(Utc::now()) - Utc::now();
            tokio::time::sleep(wait.to_std().unwrap_or_default().min(RETRY_DELAY)).await;
        }
    });
}

async fn run_and_log(state: &AppState, day: NaiveDate) -> bool {
    let store = state.storage.backup_store().expect("checked at start");
    let run = tokio::time::timeout(RUN_TIMEOUT, run(&state.db, store, day)).await;
    match run.unwrap_or_else(|_| Err(anyhow::anyhow!("took longer than {RUN_TIMEOUT:?}"))) {
        Ok(Outcome::Saved { name, removed }) => {
            tracing::info!(name, removed_old = removed, "database backup saved");
            true
        }
        Ok(Outcome::AlreadyStored { name }) => {
            tracing::info!(name, "database backup for today is already stored");
            true
        }
        Err(e) => {
            tracing::error!(
                error = format!("{e:#}"),
                "database backup FAILED, next try in an hour"
            );
            false
        }
    }
}

/// Makes the copy for `day` unless it is already stored, then clears out old copies.
pub async fn run(pool: &SqlitePool, store: &dyn BackupStore, day: NaiveDate) -> Result<Outcome> {
    let name = file_name(day);
    let mut stored = list(store).await.context("list backups")?;
    if stored.iter().any(|b| b.name == name) {
        return Ok(Outcome::AlreadyStored { name });
    }

    let copy = snapshot(pool).await.context("copy the database")?;
    store
        .save_backup(&name, &copy.0)
        .await
        .context("store the copy")?;

    // Only reached with today's copy safely stored. It counts, so there is always one left.
    stored.push(StoredBackup {
        id: String::new(),
        name: name.clone(),
    });
    note_newest(&stored);
    let mut removed = 0;
    for old in expired(&stored) {
        match store.delete_backup(old).await {
            Ok(()) => removed += 1,
            Err(e) => {
                tracing::warn!(name = old.name, error = %e, "could not remove an old backup")
            }
        }
    }
    Ok(Outcome::Saved { name, removed })
}

/// Whether the copy that is due at `now` is there.
pub async fn is_stored(store: &dyn BackupStore, now: DateTime<Utc>) -> Result<bool, AppError> {
    let name = file_name(backup_day(now));
    Ok(list(store).await?.iter().any(|b| b.name == name))
}

async fn list(store: &dyn BackupStore) -> Result<Vec<StoredBackup>, AppError> {
    let stored = store.list_backups().await?;
    note_newest(&stored);
    Ok(stored)
}

fn note_newest(stored: &[StoredBackup]) {
    let newest = stored.iter().filter_map(|b| day_of(&b.name)).max();
    let since = newest.map(|day| start_of(day).timestamp() as f64);
    METRICS.backup_newest.set(since);
}

/// A temporary file, removed when dropped.
struct TempCopy(PathBuf);

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A consistent single-file copy of the running database, checked, without anyone's login.
async fn snapshot(pool: &SqlitePool) -> Result<TempCopy> {
    let live = pool.connect_options();
    // Next to the database: /tmp in the pod is small, and going over its limit evicts the pod.
    let mut path = live.get_filename().as_os_str().to_owned();
    path.push(".backup-tmp");
    let copy = TempCopy(PathBuf::from(path));
    if copy.0.exists() {
        std::fs::remove_file(&copy.0).context("remove an unfinished copy")?;
    }
    let target = copy.0.to_str().context("database path is not UTF-8")?;

    // Reads one moment in time, WAL included, while others keep reading and writing.
    let mut db = (*live).clone().connect().await?;
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&mut db)
        .await?;
    db.close().await?;

    let mut db = SqliteConnectOptions::new()
        .filename(&copy.0)
        // A crash must not leave a journal behind that the next copy would be mixed with.
        .journal_mode(SqliteJournalMode::Off)
        // Overwrites deleted rows instead of only unlinking them.
        .pragma("secure_delete", "ON")
        .connect()
        .await?;
    // Everyone logs in with LINE again after a restore; a login that ended must not come back.
    sqlx::query("DELETE FROM sessions").execute(&mut db).await?;
    let check: String = sqlx::query_scalar("PRAGMA integrity_check(1)")
        .fetch_one(&mut db)
        .await?;
    db.close().await?;
    ensure!(check == "ok", "integrity check of the copy: {check}");
    Ok(copy)
}

fn file_name(day: NaiveDate) -> String {
    format!("omohide-{day}.db")
}

pub fn day_of(name: &str) -> Option<NaiveDate> {
    let day = name.strip_prefix("omohide-")?.strip_suffix(".db")?;
    let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    (file_name(day) == name).then_some(day)
}

pub fn japan(time: DateTime<Utc>) -> DateTime<FixedOffset> {
    time.with_timezone(&FixedOffset::east_opt(JST_OFFSET_SECS).expect("valid offset"))
}

/// The day a copy made at `now` counts for: days change at 03:00 in Japan.
pub fn backup_day(now: DateTime<Utc>) -> NaiveDate {
    (japan(now) - TimeDelta::hours(BACKUP_HOUR)).date_naive()
}

/// When that day began.
pub fn start_of(day: NaiveDate) -> DateTime<Utc> {
    let midnight = day.and_hms_opt(0, 0, 0).expect("valid time").and_utc();
    midnight - TimeDelta::seconds(JST_OFFSET_SECS.into()) + TimeDelta::hours(BACKUP_HOUR)
}

fn next_backup_time(now: DateTime<Utc>) -> DateTime<Utc> {
    start_of(backup_day(now) + TimeDelta::days(1))
}

/// Copies past both limits. Counted in copies, not in age, so a long pause removes nothing.
/// A file with any other name is never in the result.
fn expired(stored: &[StoredBackup]) -> Vec<&StoredBackup> {
    let mut dated: Vec<_> = stored
        .iter()
        .filter_map(|b| Some((day_of(&b.name)?, b)))
        .collect();
    dated.sort_by_key(|(day, _)| *day);

    let mut first_of_month: Vec<NaiveDate> = Vec::new();
    for (day, _) in &dated {
        let month = (day.year(), day.month());
        if first_of_month.last().map(|d| (d.year(), d.month())) != Some(month) {
            first_of_month.push(*day);
        }
    }
    let monthly = &first_of_month[first_of_month.len().saturating_sub(KEEP_MONTHLY)..];

    dated.truncate(dated.len().saturating_sub(KEEP_DAILY));
    dated.retain(|(day, _)| !monthly.contains(day));
    dated.into_iter().map(|(_, b)| b).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(utc: &str) -> DateTime<Utc> {
        utc.parse().unwrap()
    }

    fn copies(days: impl IntoIterator<Item = NaiveDate>) -> Vec<StoredBackup> {
        days.into_iter()
            .map(|d| StoredBackup {
                id: d.to_string(),
                name: file_name(d),
            })
            .collect()
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn a_day_starts_at_three_in_the_morning_in_japan() {
        assert_eq!(backup_day(at("2026-12-29T17:59:59Z")), day("2026-12-29"));
        assert_eq!(backup_day(at("2026-12-29T18:00:00Z")), day("2026-12-30"));
        assert_eq!(
            next_backup_time(at("2026-12-29T17:59:59Z")),
            at("2026-12-29T18:00:00Z")
        );
        assert_eq!(
            next_backup_time(at("2026-12-29T18:00:00Z")),
            at("2026-12-30T18:00:00Z")
        );
    }

    /// Runs the clean-up after each day's copy, as the server does.
    #[test]
    fn two_years_of_copies_shrink_to_thirty_days_and_twelve_months() {
        let mut stored = Vec::new();
        for d in day("2025-01-10").iter_days().take(730) {
            stored.extend(copies([d]));
            let old: Vec<String> = expired(&stored).iter().map(|b| b.id.clone()).collect();
            stored.retain(|b| !old.contains(&b.id));
        }
        // The last one is from 2027-01-09.
        let kept: Vec<&str> = stored.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(kept.len(), 11 + 30);
        assert_eq!(kept[..2], ["2026-02-01", "2026-03-01"]);
        assert_eq!(kept[10..12], ["2026-12-01", "2026-12-11"]);
        assert_eq!(kept[kept.len() - 1], "2027-01-09");
    }

    #[test]
    fn age_alone_never_removes_a_copy() {
        let stored = copies([day("2020-01-01"), day("2020-01-02"), day("2026-12-29")]);
        assert_eq!(expired(&stored), Vec::<&StoredBackup>::new());
    }

    #[test]
    fn files_with_other_names_are_never_removed() {
        let mut stored = copies(day("2026-01-01").iter_days().take(60));
        for name in [
            "omohide-2020-01-02 keep.db",
            "omohide-2020-1-2.db",
            "photo.jpg",
            "omohide-2020-13-01.db",
        ] {
            stored.push(StoredBackup {
                id: "other".into(),
                name: name.into(),
            });
        }
        let old = expired(&stored);
        assert_eq!(old.len(), 29);
        assert!(old.iter().all(|b| b.id != "other"));
    }
}
