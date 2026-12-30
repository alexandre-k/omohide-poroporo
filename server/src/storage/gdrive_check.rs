//! Answers the owner's question whether the encryption can be relied on: does the key open
//! everything, would the photos open without this server, is the backup good, and is every photo
//! still the one that was sent.
//!
//! It takes the way of someone who lost the server: the album's keys come from the file in Drive,
//! and each file is opened from its first to its last byte by the `age` library alone. What the
//! database knows is only used to compare. It reads and never changes, repairs or deletes
//! anything in Drive, and what it opens stays in memory.
//!
//! What it cannot see is whether the copy of the owner's key outside of this server is right. That
//! takes scripts/check_recovery.py, on a computer.

use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use bytes::Bytes;
use chrono::{NaiveDate, TimeDelta, Utc};
use futures_util::{StreamExt, TryStreamExt};
use md5::{Digest, Md5};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteOwnedBuf};

use crate::{
    backup,
    encryption::{Keyring, Unreadable},
    error::AppError,
};

use super::{
    BackupFound, CheckReport, FileFound, FilesFound, KeysFound,
    gdrive::GDriveStorage,
    gdrive_album::Folder,
    gdrive_backup::{BACKUP, UNCHECKED},
    gdrive_convert::{converted_name, paced},
    gdrive_encryption::SEALED_SUFFIX,
};

/// What a quick check looks at: enough to notice when something is wrong with all of them.
const QUICK_FILES: usize = 10;
const QUICK_BYTES: i64 = 100_000_000;
/// After this many tries, ten minutes apart, a file counts as unreadable.
const TRIES: i64 = 3;
/// Tonight's copy may still be on its way.
const BACKUP_DAYS: TimeDelta = TimeDelta::days(1);
const BAD_FILES_SHOWN: i64 = 20;

const BAD: &str =
    "found IN ('missing', 'in_trash', 'damaged', 'other_key', 'other_file', 'differs')";

#[derive(sqlx::FromRow)]
struct Check {
    everything: bool,
    started_at: i64,
    finished_at: Option<i64>,
    keys: Option<KeysFound>,
    backup: Option<BackupFound>,
    backup_day: Option<String>,
}

/// What the database says about an encrypted file.
#[derive(sqlx::FromRow)]
struct Known {
    header: Vec<u8>,
    size_bytes: Option<i64>,
    md5: Option<String>,
}

/// How a file read from its first to its last byte.
struct ReadThrough {
    outcome: Result<(), Unreadable>,
    /// As many bytes as asked for, or all of a shorter file.
    first: Vec<u8>,
}

enum Trouble {
    /// Nothing can be looked at now.
    Drive(AppError),
    /// Only this file did not arrive.
    File(AppError),
}

impl From<AppError> for Trouble {
    fn from(e: AppError) -> Self {
        Trouble::Drive(e)
    }
}

impl From<sqlx::Error> for Trouble {
    fn from(e: sqlx::Error) -> Self {
        Trouble::Drive(e.into())
    }
}

impl GDriveStorage {
    async fn check_now(&self) -> Result<Option<Check>, AppError> {
        Ok(sqlx::query_as(
            "SELECT everything, started_at, finished_at, keys, backup, backup_day
             FROM encryption_check",
        )
        .fetch_optional(&self.db)
        .await?)
    }

    pub(super) async fn report(&self) -> Result<Option<CheckReport>, AppError> {
        let Some(check) = self.check_now().await? else {
            return Ok(None);
        };
        let counts: Vec<(Option<FileFound>, i64)> =
            sqlx::query_as("SELECT found, COUNT(*) FROM encryption_checked_files GROUP BY found")
                .fetch_all(&self.db)
                .await?;
        let mut files = FilesFound::default();
        for (found, count) in counts {
            files.total += count;
            *match found {
                None => &mut files.left,
                Some(FileFound::Same) => &mut files.same,
                Some(FileFound::Opens) => &mut files.opens,
                Some(FileFound::NotEncrypted) => &mut files.not_encrypted,
                Some(FileFound::Unread) => &mut files.unread,
                Some(_) => &mut files.bad,
            } += count;
        }
        files.bad_files = sqlx::query_as(&format!(
            "SELECT m.id AS moment_id, m.media_type, m.captured_at, c.found
             FROM encryption_checked_files c JOIN moments m ON m.id = c.moment_id
             WHERE {BAD} ORDER BY m.captured_at LIMIT ?"
        ))
        .bind(BAD_FILES_SHOWN)
        .fetch_all(&self.db)
        .await?;
        Ok(Some(CheckReport {
            everything: check.everything,
            started_at: check.started_at,
            waiting: check.finished_at.is_none() && self.check_waits.load(Ordering::Relaxed),
            finished_at: check.finished_at,
            keys: check.keys,
            backup: check.backup,
            backup_day: check.backup_day,
            files,
        }))
    }

    pub(super) async fn begin_check(&self, everything: bool) -> Result<(), AppError> {
        // A key with a slash was reserved but never uploaded.
        const POSTED: &str = "m.storage_backend = 'gdrive' AND m.object_key NOT LIKE '%/%'";
        let moments: Vec<String> = if everything {
            sqlx::query_scalar(&format!("SELECT id FROM moments m WHERE {POSTED}"))
                .fetch_all(&self.db)
                .await?
        } else {
            // The newest one tells whether uploads work now. The others are a sample.
            let encrypted: Vec<(String, i64)> = sqlx::query_as(&format!(
                "SELECT m.id, COALESCE(e.size_bytes, 0) FROM moments m
                 JOIN drive_encrypted_files e ON e.drive_id = m.object_key
                 WHERE {POSTED} AND COALESCE(e.size_bytes, 0) <= ?
                 ORDER BY m.created_at = (SELECT MAX(created_at) FROM moments) DESC, RANDOM()"
            ))
            .bind(QUICK_BYTES)
            .fetch_all(&self.db)
            .await?;
            let mut left = QUICK_BYTES;
            encrypted
                .into_iter()
                .filter(|(_, size)| {
                    let fits = *size <= left;
                    left -= if fits { *size } else { 0 };
                    fits
                })
                .map(|(id, _)| id)
                .take(QUICK_FILES)
                .collect()
        };

        let mut tx = self.db.begin().await?;
        for sql in [
            "DELETE FROM encryption_check",
            "DELETE FROM encryption_checked_files",
        ] {
            sqlx::query(sql).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO encryption_check (id, everything, started_at) VALUES (1, ?, ?)")
            .bind(everything)
            .bind(Utc::now().timestamp())
            .execute(&mut *tx)
            .await?;
        for id in moments {
            sqlx::query("INSERT INTO encryption_checked_files (moment_id) VALUES (?)")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.check_waits.store(false, Ordering::Relaxed);
        self.check_wake.notify_one();
        Ok(())
    }

    pub(super) async fn end_check(&self) -> Result<(), AppError> {
        sqlx::query("UPDATE encryption_check SET finished_at = ? WHERE finished_at IS NULL")
            .bind(Utc::now().timestamp())
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub(super) async fn go_on_checking(&self) -> Result<(), AppError> {
        let _one_at_a_time = self.check_lock.lock().await;
        loop {
            let done = tokio::select! {
                // Stopped or started anew, also in the middle of a long video.
                biased;
                _ = self.check_wake.notified() => continue,
                done = self.check_pass() => done,
            };
            self.check_waits.store(done.is_err(), Ordering::Relaxed);
            return done;
        }
    }

    async fn check_pass(&self) -> Result<(), AppError> {
        let Some(check) = self.check_now().await?.filter(|c| c.finished_at.is_none()) else {
            return Ok(());
        };
        let (found, keys) = self.look_at_keys().await?;
        sqlx::query("UPDATE encryption_check SET keys = ?")
            .bind(found)
            .execute(&self.db)
            .await?;
        if check.backup.is_none() {
            let (found, day) = match self.look_at_backup(&keys).await {
                Ok(found) => found,
                Err(Trouble::Drive(e) | Trouble::File(e)) => return Err(e),
            };
            sqlx::query("UPDATE encryption_check SET backup = ?, backup_day = ?")
                .bind(found)
                .bind(day.map(|d| d.to_string()))
                .execute(&self.db)
                .await?;
        }

        let waiting: Vec<String> = sqlx::query_scalar(
            "SELECT moment_id FROM encryption_checked_files WHERE found IS NULL
             ORDER BY tries, rowid",
        )
        .fetch_all(&self.db)
        .await?;
        let mut unread = 0;
        for moment in waiting {
            match self.look_at_moment(&moment, &keys).await {
                Ok(Some(found)) => {
                    if !matches!(
                        found,
                        FileFound::Same | FileFound::Opens | FileFound::NotEncrypted
                    ) {
                        tracing::warn!(moment, ?found, "the check found a file that is not right");
                    }
                    sqlx::query(
                        "UPDATE encryption_checked_files SET found = ? WHERE moment_id = ?",
                    )
                    .bind(found)
                    .bind(&moment)
                    .execute(&self.db)
                    .await?;
                }
                // Deleted since the check began.
                Ok(None) => {
                    sqlx::query("DELETE FROM encryption_checked_files WHERE moment_id = ?")
                        .bind(&moment)
                        .execute(&self.db)
                        .await?;
                }
                Err(Trouble::Drive(e)) => return Err(e),
                Err(Trouble::File(e)) => {
                    tracing::warn!(moment, error = %e, "a file to check did not arrive");
                    let found: Option<FileFound> = sqlx::query_scalar(
                        "UPDATE encryption_checked_files SET tries = tries + 1,
                             found = CASE WHEN tries + 1 >= ? THEN 'unread' END
                         WHERE moment_id = ? RETURNING found",
                    )
                    .bind(TRIES)
                    .bind(&moment)
                    .fetch_one(&self.db)
                    .await?;
                    unread += usize::from(found.is_none());
                }
            }
        }
        if unread > 0 {
            return Err(AppError::Storage(format!("{unread} files did not arrive")));
        }
        self.end_check().await?;
        tracing::info!(
            everything = check.everything,
            "the check of the encryption is done"
        );
        Ok(())
    }

    /// Also gives the keys to open files with: those from Drive, which is all that is left when
    /// the server is gone. This server's own when those are not usable, so that the photos
    /// themselves are still looked at.
    async fn look_at_keys(&self) -> Result<(KeysFound, Arc<Keyring>), AppError> {
        let owner = self.owner_keys()?;
        let used = self.keys_in_use().await?;
        let row = self.locked_keys().await?;
        if row.is_none() && used.is_empty() {
            return Ok((KeysFound::NotUsed, Arc::new(owner.clone())));
        }
        let files = match self.existing_folder(&Folder::App.key()).await? {
            Some(folder) => self.key_files_in(&folder, owner).await?,
            None => Vec::new(),
        };
        let any = !files.is_empty();
        let there = files
            .into_iter()
            .filter_map(|f| f.keys)
            .reduce(|a, b| a.and(&b));
        let complete = |keys: &Keyring| used.iter().all(|(key, _)| keys.has(key));
        let here = row.and_then(|r| owner.unlock(&r.locked).ok());
        let found = match there {
            None if any => KeysFound::DoesNotOpen,
            None => KeysFound::Missing,
            Some(there) if !complete(&there) => KeysFound::Incomplete,
            Some(there) => {
                let found = match here.as_ref().is_some_and(complete) {
                    true => KeysFound::Ok,
                    false => KeysFound::DatabaseDiffers,
                };
                return Ok((found, Arc::new(there)));
            }
        };
        Ok((found, self.keys()?))
    }

    /// None: the moment is gone.
    async fn look_at_moment(
        &self,
        moment: &str,
        keys: &Keyring,
    ) -> Result<Option<FileFound>, Trouble> {
        let file_of = async || -> Result<Option<String>, Trouble> {
            let key = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = ?");
            Ok(key.bind(moment).fetch_optional(&self.db).await?)
        };
        let mut id = file_of().await?;
        while let Some(file) = &id {
            let found = self.look_at_file(file, keys).await;
            // Deleted or encrypted while it was read.
            let now = file_of().await?;
            if now == id {
                return found.map(Some);
            }
            id = now;
        }
        Ok(None)
    }

    async fn look_at_file(&self, id: &str, keys: &Keyring) -> Result<FileFound, Trouble> {
        let Some(meta) = self.metadata(id).await? else {
            return Ok(FileFound::Missing);
        };
        if meta.trashed {
            return Ok(FileFound::InTrash);
        }
        let known: Option<Known> = sqlx::query_as(
            "SELECT header, size_bytes, md5 FROM drive_encrypted_files WHERE drive_id = ?",
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await?;
        let Some(known) = known else {
            return Ok(FileFound::NotEncrypted);
        };
        let stored = size_of(meta.size.as_deref())?;
        let (mut md5, mut size) = (Md5::new(), 0);
        let read = self
            .read_through(id, stored, keys, known.header.len(), |part| {
                md5.update(part);
                size += part.len() as i64;
            })
            .await?;
        let right_file = read.first == known.header;
        Ok(match read.outcome {
            Err(Unreadable::Damaged) => FileFound::Damaged,
            // It opens with nothing the album has, or shows something else.
            _ if !right_file => FileFound::OtherFile,
            Err(Unreadable::OtherKey) => FileFound::OtherKey,
            Ok(()) if known.size_bytes.is_some_and(|expected| expected != size) => {
                FileFound::Differs
            }
            Ok(()) => match known.md5 {
                None => FileFound::Opens,
                Some(original) if original.eq_ignore_ascii_case(&hex::encode(md5.finalize())) => {
                    FileFound::Same
                }
                Some(_) => FileFound::Differs,
            },
        })
    }

    /// Reads and opens a file of `size` bytes, all of it, at the pace of background work.
    async fn read_through(
        &self,
        id: &str,
        size: u64,
        keys: &Keyring,
        first: usize,
        see: impl FnMut(&[u8]),
    ) -> Result<ReadThrough, Trouble> {
        // Drive cannot be asked for a part of nothing.
        if size == 0 {
            return Ok(ReadThrough {
                outcome: Err(Unreadable::Damaged),
                first: Vec::new(),
            });
        }
        let begin = Arc::new(Mutex::new(Vec::with_capacity(first)));
        let arrived = Arc::new(AtomicU64::new(0));
        let broke_off = Arc::new(AtomicBool::new(false));
        let body = {
            let (begin, arrived, broke_off) = (begin.clone(), arrived.clone(), broke_off.clone());
            self.stored_bytes(id, 0..size)
                .await
                .map_err(Trouble::File)?
                .map_err(io::Error::other)
                .inspect(move |part| match part {
                    Ok(part) => {
                        let mut begin = begin.lock().expect("never poisoned");
                        let missing = (first - begin.len()).min(part.len());
                        begin.extend_from_slice(&part[..missing]);
                        arrived.fetch_add(part.len() as u64, Ordering::Relaxed);
                    }
                    Err(_) => broke_off.store(true, Ordering::Relaxed),
                })
        };
        let body = Box::pin(paced(body, self.family.clone())).into_async_read();
        let outcome = keys.read_as_age_does(body, see).await;
        // Nothing can be said about a file from a broken connection.
        let short = outcome.is_ok() && arrived.load(Ordering::Relaxed) != size;
        if broke_off.load(Ordering::Relaxed) || short {
            let lost = "Drive download: the connection broke off".to_string();
            return Err(Trouble::File(AppError::Storage(lost)));
        }
        let first = std::mem::take(&mut *begin.lock().expect("never poisoned"));
        Ok(ReadThrough { outcome, first })
    }

    async fn look_at_backup(
        &self,
        keys: &Keyring,
    ) -> Result<(BackupFound, Option<NaiveDate>), Trouble> {
        let copies = match self.existing_folder(&Folder::Backups.key()).await? {
            Some(folder) => self.marked_files(&folder, BACKUP).await?,
            None => Vec::new(),
        };
        let newest = copies
            .into_iter()
            .filter(|c| !c.name.ends_with(UNCHECKED))
            .filter_map(|c| Some((backup::day_of(&converted_name(&c.name, false))?, c)))
            .max_by_key(|(day, copy)| (*day, copy.name.ends_with(SEALED_SUFFIX)));
        let Some((day, copy)) = newest else {
            return Ok((BackupFound::Missing, None));
        };
        let size = match self.metadata(&copy.id).await? {
            Some(meta) => size_of(meta.size.as_deref())?,
            None => return Ok((BackupFound::Missing, None)),
        };
        let mut database = Vec::with_capacity(size as usize);
        let outcome = if copy.name.ends_with(SEALED_SUFFIX) {
            let see = |part: &[u8]| database.extend_from_slice(part);
            self.read_through(&copy.id, size, keys, 0, see)
                .await?
                .outcome
        } else if size == 0 {
            Err(Unreadable::Damaged)
        } else {
            let body = self.stored_bytes(&copy.id, 0..size).await?;
            let mut body = Box::pin(paced(body.map_err(io::Error::other), self.family.clone()));
            while let Some(part) = body.next().await {
                let part: Bytes =
                    part.map_err(|e| AppError::Storage(format!("Drive download: {e}")))?;
                database.extend_from_slice(&part);
            }
            Ok(())
        };
        let found = match outcome {
            Err(Unreadable::OtherKey) => BackupFound::DoesNotOpen,
            Err(Unreadable::Damaged) => BackupFound::Damaged,
            Ok(()) => match self.look_into_backup(&database, day, keys).await? {
                BackupFound::Ok if day < backup::backup_day(Utc::now()) - BACKUP_DAYS => {
                    BackupFound::Old
                }
                found => found,
            },
        };
        Ok((found, Some(day)))
    }

    /// Whether a restore from this database gives the album back: its people, every post that was
    /// there that day, and what the encrypted files among them need.
    async fn look_into_backup(
        &self,
        database: &[u8],
        day: NaiveDate,
        keys: &Keyring,
    ) -> Result<BackupFound, AppError> {
        #[derive(sqlx::FromRow)]
        struct Post {
            id: String,
            object_key: String,
            header: Option<Vec<u8>>,
        }
        const POSTS: &str = "SELECT m.id, m.object_key, e.header FROM moments m
             LEFT JOIN drive_encrypted_files e ON e.drive_id = m.object_key";

        // In memory, so that it is on no disk, whatever happens.
        let mut copy = SqliteConnection::connect("sqlite::memory:").await?;
        let content = async {
            copy.deserialize(None, SqliteOwnedBuf::try_from(database)?, true)
                .await?;
            let check: String = sqlx::query_scalar("PRAGMA integrity_check(1)")
                .fetch_one(&mut copy)
                .await?;
            if check != "ok" {
                return Ok(None);
            }
            let owners: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM members WHERE role = 'owner'")
                    .fetch_one(&mut copy)
                    .await?;
            let posts: Vec<Post> = sqlx::query_as(POSTS).fetch_all(&mut copy).await?;
            let used: Vec<String> =
                sqlx::query_scalar("SELECT DISTINCT recipient FROM drive_encrypted_files")
                    .fetch_all(&mut copy)
                    .await?;
            Ok::<_, sqlx::Error>(Some((owners, posts, used)))
        };
        let content = content.await;
        copy.close().await?;
        let (owners, posts, used) = match content {
            Ok(Some(content)) => content,
            Ok(None) => return Ok(BackupFound::Damaged),
            Err(e) => {
                tracing::warn!(error = %e, "the newest copy of the database cannot be read");
                return Ok(BackupFound::Damaged);
            }
        };

        // Posted before the copy was made and still there.
        let expected: Vec<Post> = sqlx::query_as(&format!("{POSTS} WHERE m.created_at < ?"))
            .bind(backup::start_of(day).timestamp())
            .fetch_all(&self.db)
            .await?;
        let in_copy: HashMap<&str, &Post> = posts.iter().map(|p| (p.id.as_str(), p)).collect();
        let has = |post: &Post| {
            in_copy.get(post.id.as_str()).is_some_and(|there| {
                // Encrypted since then: the copy still knows the original.
                there.object_key != post.object_key || there.header == post.header
            })
        };
        let owner = self.owner_keys()?;
        let opens: HashSet<_> = used
            .iter()
            .filter(|k| keys.has(k) || owner.has(k))
            .collect();
        Ok(
            if owners > 0 && expected.iter().all(has) && opens.len() == used.len() {
                BackupFound::Ok
            } else {
                BackupFound::Incomplete
            },
        )
    }
}

fn size_of(size: Option<&str>) -> Result<u64, AppError> {
    size.and_then(|s| s.parse().ok())
        .ok_or_else(|| AppError::Storage("Drive gave no size".into()))
}
