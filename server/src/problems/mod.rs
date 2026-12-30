//! Tells owners when something stays broken that nobody would notice: once on LINE when it has
//! lasted long enough to matter, and once when it works again. Until then the album shows it too,
//! which also covers the case that LINE is what does not work.
//!
//! Every ten minutes `Watch::check` looks at the things themselves (does Google answer, is
//! today's backup in Drive), not at what other tasks report, so a task that died is noticed as
//! well. What it finds is kept in the database, so a restart neither forgets nor repeats a
//! message.
//!
//! A server that is off cannot say so. That takes something outside of it.

mod problem;

use std::{
    ffi::CString,
    future::Future,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Result;
use chrono::{DateTime, TimeDelta, Timelike, Utc};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::{
    backup::{self, japan},
    error::AppError,
    metrics::METRICS,
    notify::line_messaging::{Delivery, LineMessagingNotifier, TokenRefused},
    state::AppState,
    storage::StorageCheck,
};
pub use problem::Explanation;
use problem::Problem;

/// After the backup has had its first try.
const START_DELAY: Duration = Duration::from_secs(5 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(300);
const LINE_TIMEOUT: Duration = Duration::from_secs(20);

/// Nobody has to fix a photo album at night. Hours in Japan.
const FIRST_HOUR: u32 = 8;
const LAST_HOUR: u32 = 20;

/// Without a check for this long, nobody knows whether it was broken all the time.
const BLIND_AFTER: TimeDelta = TimeDelta::minutes(60);

const DISK_LOW: u64 = 1_000_000_000;
pub const DRIVE_LOW: u64 = 5_000_000_000;

#[derive(Debug, Clone, Copy)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

pub struct Watch {
    state: AppState,
    /// None: LINE messages are not set up, and only the album shows problems.
    pub(crate) line: Option<LineMessagingNotifier>,
    disk: Box<dyn Fn() -> Option<Space> + Send + Sync>,
}

enum Finding {
    Works(&'static str),
    Broken(Problem),
}
use Finding::{Broken, Works};

pub fn spawn(state: AppState) {
    let token = state.config.line.messaging_channel_access_token.clone();
    let line = token.map(|token| LineMessagingNotifier::new(token, state.http.clone()));
    let database: PathBuf = state.db.connect_options().get_filename().to_owned();
    let watch = Watch::new(state, line, Box::new(move || disk_space(&database)));
    tokio::spawn(async move {
        tokio::time::sleep(START_DELAY).await;
        loop {
            let check = tokio::time::timeout(CHECK_TIMEOUT, watch.check(Utc::now())).await;
            if let Err(e) = check.unwrap_or_else(|e| Err(e.into())) {
                tracing::error!(error = format!("{e:#}"), "could not check for problems");
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

impl Watch {
    pub fn new(
        state: AppState,
        line: Option<LineMessagingNotifier>,
        disk: Box<dyn Fn() -> Option<Space> + Send + Sync>,
    ) -> Self {
        Self { state, line, disk }
    }

    pub async fn check(&self, now: DateTime<Utc>) -> Result<()> {
        // LINE last: when it hangs, the rest is already written down.
        let mut findings = self.check_disk();
        findings.extend(self.check_storage(now).await);
        for finding in findings {
            record(&self.state.db, finding, now).await?;
        }
        if let Some(line) = &self.line {
            for finding in self.check_line(line).await? {
                record(&self.state.db, finding, now).await?;
            }
            self.tell(line, now).await?;
        }
        METRICS.problems_checked.set_now();
        Ok(())
    }

    fn check_disk(&self) -> Vec<Finding> {
        let Some(space) = (self.disk)() else {
            return Vec::new();
        };
        // On a small volume, a gigabyte may be more than there ever is.
        let low = DISK_LOW.min(space.total / 10);
        space_finding(space.free, low, Problem::Disk)
            .into_iter()
            .collect()
    }

    async fn check_storage(&self, now: DateTime<Utc>) -> Vec<Finding> {
        let storage = &self.state.storage;
        let mut findings = Vec::new();
        match storage.check().await {
            None => return findings,
            // The backup cannot work either. That is no problem of its own.
            Some(StorageCheck::Refused) => return vec![Broken(Problem::DriveRefused)],
            Some(StorageCheck::Unreachable) => return vec![Broken(Problem::DriveUnreachable)],
            Some(StorageCheck::Works { free }) => {
                findings.push(Works("drive"));
                // None: no limit.
                let free = free.unwrap_or(u64::MAX);
                findings.extend(space_finding(free, DRIVE_LOW, Problem::DriveSpace));
            }
        }
        if let Some(store) = storage.backup_store() {
            findings.push(match backup::is_stored(store, now).await {
                Ok(true) => Works("backup"),
                Ok(false) => Broken(Problem::Backup),
                Err(e) => {
                    tracing::warn!(error = %e, "could not look for today's backup");
                    Broken(Problem::Backup)
                }
            });
        }
        findings
    }

    async fn check_line(&self, line: &LineMessagingNotifier) -> Result<Vec<Finding>> {
        let month = match in_time(line.monthly_messages()).await {
            Ok(month) => month,
            Err(e) => {
                tracing::warn!(
                    error = format!("{e:#}"),
                    "LINE does not answer as it should"
                );
                let refused = e.is::<TokenRefused>();
                return Ok(vec![Broken(if refused {
                    Problem::LineRefused
                } else {
                    Problem::LineUnreachable
                })]);
            }
        };
        let mut findings = vec![Works("line")];
        let messages = &METRICS.line_messages;
        messages.set("used", Some(month.used as f64));
        messages.set("limit", month.limit.map(|limit| limit as f64));

        // A post goes to everybody but its author, and on LINE only to those whom the album's own
        // notifications do not reach.
        let reached = self.state.notifier.push.reached_members().await?;
        let readers: i64 = sqlx::query_scalar(
            "SELECT MIN(COUNT(*), MAX(COUNT(*) - 1, 1)) FROM subscriber_settings s
             JOIN members m ON m.id = s.member_id
             WHERE s.enabled = 1 AND s.notify_line = 1
               AND m.retired = 0 AND m.can_login = 1 AND m.line_user_id IS NOT NULL
               AND m.id NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(serde_json::json!(reached).to_string())
        .fetch_one(&self.state.db)
        .await?;
        findings.push(match month.limit {
            Some(limit) if limit - month.used < readers => Broken(Problem::LineQuota),
            _ => Works(Problem::LineQuota.area()),
        });

        let mut all_reached = true;
        for owner in owners(&self.state.db).await? {
            match in_time(line.can_reach(&owner)).await {
                Ok(true) => {}
                Ok(false) => {
                    findings.push(Broken(Problem::LineFriend));
                    return Ok(findings);
                }
                Err(e) => {
                    tracing::warn!(
                        error = format!("{e:#}"),
                        "could not ask LINE about an owner"
                    );
                    all_reached = false;
                }
            }
        }
        if all_reached {
            findings.push(Works(Problem::LineFriend.area()));
        }
        Ok(findings)
    }

    /// Sends what is still to be said. What LINE does not take now is tried at the next check.
    async fn tell(&self, line: &LineMessagingNotifier, now: DateTime<Utc>) -> Result<()> {
        if !(FIRST_HOUR..=LAST_HOUR).contains(&japan(now).hour()) {
            return Ok(());
        }
        let pool = &self.state.db;
        let to = owners(pool).await?;
        if to.is_empty() {
            return Ok(());
        }
        for mut row in rows(pool).await? {
            let Some(problem) = Problem::from_code(&row.problem) else {
                continue;
            };
            let open = row.raised_at.is_some() && row.told_at.is_none();
            if !problem.goes_to_line() || !(open || row.fixed_at.is_some()) {
                continue;
            }
            let text = match row.fixed_at {
                Some(_) => problem.all_clear(),
                None => problem.alert(row.since()),
            };
            let tried_before = row.tried_at.replace(now.timestamp());
            save(pool, &row).await?;
            match in_time(line.multicast_text(&to, &text, &row.retry_key)).await {
                Ok(Delivery::Accepted) => {
                    tracing::info!(
                        problem = row.problem,
                        fixed = row.fixed_at.is_some(),
                        owners = to.len(),
                        "told the owners on LINE"
                    );
                    if row.fixed_at.is_some() {
                        remove(pool, &row.area).await?;
                        continue;
                    }
                    row.told_at = Some(now.timestamp());
                    row.retry_key = new_key();
                }
                Ok(Delivery::Refused(reason)) => {
                    tracing::warn!(reason, "LINE refused a message to the owners");
                    row.tried_at = tried_before;
                    row.retry_key = new_key();
                }
                Err(e) => {
                    // With the same key it cannot arrive twice.
                    tracing::warn!(
                        error = format!("{e:#}"),
                        "LINE did not confirm a message to the owners"
                    );
                }
            }
            save(pool, &row).await?;
        }
        Ok(())
    }
}

/// None: neither low nor clearly enough. Whatever was the case before still holds, so that space
/// around the limit does not bring a message with every photo.
fn space_finding(free: u64, low: u64, problem: Problem) -> Option<Finding> {
    if free < low {
        Some(Broken(problem))
    } else if free >= low + low / 2 {
        Some(Works(problem.area()))
    } else {
        None
    }
}

async fn in_time<T>(call: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(LINE_TIMEOUT, call).await?
}

/// Owners who have joined with LINE. Their switch for new photos does not turn this off.
async fn owners(pool: &SqlitePool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT line_user_id FROM members
         WHERE role = 'owner' AND can_login = 1 AND retired = 0 AND line_user_id IS NOT NULL
         ORDER BY sort_order",
    )
    .fetch_all(pool)
    .await
}

#[derive(sqlx::FromRow)]
struct Row {
    area: String,
    problem: String,
    since: i64,
    seen_at: i64,
    raised_at: Option<i64>,
    tried_at: Option<i64>,
    told_at: Option<i64>,
    fixed_at: Option<i64>,
    retry_key: String,
}

impl Row {
    fn is_open(&self) -> bool {
        self.raised_at.is_some() && self.fixed_at.is_none()
    }

    fn since(&self) -> DateTime<Utc> {
        DateTime::from_timestamp(self.since, 0).unwrap_or_default()
    }
}

fn new_key() -> String {
    Uuid::new_v4().to_string()
}

async fn rows(pool: &SqlitePool) -> Result<Vec<Row>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM problems ORDER BY raised_at, area")
        .fetch_all(pool)
        .await
}

async fn find(pool: &SqlitePool, area: &str) -> Result<Option<Row>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM problems WHERE area = ?")
        .bind(area)
        .fetch_optional(pool)
        .await
}

async fn save(pool: &SqlitePool, row: &Row) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT OR REPLACE INTO problems
           (area, problem, since, seen_at, raised_at, tried_at, told_at, fixed_at, retry_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.area)
    .bind(&row.problem)
    .bind(row.since)
    .bind(row.seen_at)
    .bind(row.raised_at)
    .bind(row.tried_at)
    .bind(row.told_at)
    .bind(row.fixed_at)
    .bind(&row.retry_key)
    .execute(pool)
    .await?;
    Ok(())
}

async fn remove(pool: &SqlitePool, area: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM problems WHERE area = ?")
        .bind(area)
        .execute(pool)
        .await?;
    Ok(())
}

async fn record(pool: &SqlitePool, finding: Finding, now: DateTime<Utc>) -> Result<()> {
    match finding {
        Works(area) => record_working(pool, area, now.timestamp()).await?,
        Broken(problem) => record_broken(pool, problem, now.timestamp()).await?,
    }
    Ok(())
}

async fn record_working(pool: &SqlitePool, area: &str, now: i64) -> Result<(), sqlx::Error> {
    let Some(mut row) = find(pool, area).await? else {
        return Ok(());
    };
    if row.tried_at.is_none() {
        // Nobody heard of it on LINE.
        return remove(pool, area).await;
    }
    if row.fixed_at.is_none() {
        tracing::info!(problem = row.problem, "works again");
        row.fixed_at = Some(now);
        row.retry_key = new_key();
        save(pool, &row).await?;
    }
    Ok(())
}

async fn record_broken(pool: &SqlitePool, problem: Problem, now: i64) -> Result<(), sqlx::Error> {
    let known = find(pool, problem.area()).await?;
    let mut row = known.unwrap_or_else(|| Row {
        area: problem.area().to_string(),
        problem: problem.code().to_string(),
        since: now,
        seen_at: now,
        raised_at: None,
        tried_at: None,
        told_at: None,
        fixed_at: None,
        retry_key: new_key(),
    });
    if row.raised_at.is_none() && now - row.seen_at > BLIND_AFTER.num_seconds() {
        row.since = now;
    }
    row.seen_at = now;
    // Broken again before the owners heard that it worked: still the same problem.
    row.fixed_at = None;
    let before = Problem::from_code(&row.problem);
    if before.is_none_or(|before| problem.is_worse_than(before)) {
        row.problem = problem.code().to_string();
        row.told_at = None;
        row.retry_key = new_key();
    }
    if row.raised_at.is_none() && now - row.since >= problem.patience().num_seconds() {
        row.raised_at = Some(now);
        tracing::error!(problem = row.problem, "a problem the owners should know of");
    }
    save(pool, &row).await
}

/// What owners see in the album.
pub async fn open(pool: &SqlitePool) -> Result<Vec<Explanation>, AppError> {
    let open = rows(pool).await?.into_iter().filter(Row::is_open);
    Ok(open
        .filter_map(|row| Some(Problem::from_code(&row.problem)?.explain(row.since())))
        .collect())
}

/// Every problem there can be, and whether the owners see it now.
pub async fn all_with_state(pool: &SqlitePool) -> Result<Vec<(&'static str, bool)>, sqlx::Error> {
    let rows = rows(pool).await?;
    let is_open = |code: &str| rows.iter().any(|row| row.problem == code && row.is_open());
    Ok(Problem::ALL
        .map(|problem| (problem.code(), is_open(problem.code())))
        .to_vec())
}

/// What is left on the disk that holds the database.
pub fn disk_space(database: &Path) -> Option<Space> {
    let folder = CString::new(database.parent()?.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `folder` ends in a zero byte, and `stat` is only read after the call filled it.
    let stat = unsafe {
        if libc::statvfs(folder.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    let block = stat.f_frsize as u64;
    Some(Space {
        // What is left for a program that is not root.
        free: stat.f_bavail as u64 * block,
        total: stat.f_blocks as u64 * block,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_space_on_a_real_disk_can_be_read() {
        let space = disk_space(&std::env::temp_dir().join("omohide.db")).unwrap();
        assert!(space.total > 1_000_000 && space.free <= space.total);
        assert!(disk_space(Path::new("/no/such/folder/omohide.db")).is_none());
    }
}
