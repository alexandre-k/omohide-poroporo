//! "On this day": photos taken on the same date in past years, once a day. Whoever takes the
//! album's own notifications gets it there, everybody else on LINE.
//!
//! LINE counts every person a message goes to, and the free plan has 200 a month that new photos
//! need too. So a message goes out only while memories stay within their share of the month
//! (`fits`). The album shows the same photos every day, which costs nothing.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, TimeDelta, Timelike, Utc};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::{
    db::MomentRow,
    notify::line_messaging::{Delivery, LineMessagingNotifier, MonthlyMessages},
    push::Message,
    state::AppState,
};

/// Japan has no daylight saving time.
const JST_OFFSET_SECS: i32 = 9 * 3600;
const SEND_HOUR: u32 = 9;
/// After a late start the message still goes out, but not in the evening or at night.
const LAST_SEND_HOUR: u32 = 19;

/// Memories may use one in this many of the month's messages.
const MEMORY_SHARE: i64 = 4;

const MAX_YEARS: usize = 5;
const MAX_CAPTION_CHARS: usize = 40;

const START_DELAY: Duration = Duration::from_secs(60);
const RETRY_DELAY: Duration = Duration::from_secs(3600);
const RUN_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent { people: usize },
    AlreadySent,
    NoPhotos,
    NobodyToTell,
    KeptForNewPhotos,
}

/// Starts the daily message, if LINE messages are set up.
pub fn spawn(state: AppState) {
    let Some(token) = state.config.line.messaging_channel_access_token.clone() else {
        return;
    };
    let line = LineMessagingNotifier::new(token, state.http.clone());
    tokio::spawn(async move {
        tokio::time::sleep(START_DELAY).await;
        let mut done = None;
        loop {
            if let Some(day) = day_to_send(Utc::now())
                && done != Some(day)
                && run_and_log(&state, &line, day).await
            {
                done = Some(day);
            }
            let wait = next_send_time(Utc::now()) - Utc::now();
            tokio::time::sleep(wait.to_std().unwrap_or_default().min(RETRY_DELAY)).await;
        }
    });
}

async fn run_and_log(state: &AppState, line: &LineMessagingNotifier, day: NaiveDate) -> bool {
    let run = tokio::time::timeout(RUN_TIMEOUT, run(state, line, day)).await;
    match run.unwrap_or_else(|_| Err(anyhow::anyhow!("took longer than {RUN_TIMEOUT:?}"))) {
        Ok(outcome) => {
            tracing::info!(%day, ?outcome, "on this day");
            true
        }
        Err(e) => {
            tracing::warn!(%day, error = format!("{e:#}"), "on this day message failed, next try in an hour");
            false
        }
    }
}

/// Sends the message for `day` unless it went out already or there is no reason to.
pub async fn run(
    state: &AppState,
    line: &LineMessagingNotifier,
    day: NaiveDate,
) -> Result<Outcome> {
    let pool = &state.db;
    let earlier: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT retry_key, sent_at FROM on_this_day_messages WHERE day = ?")
            .bind(day.to_string())
            .fetch_optional(pool)
            .await?;
    if let Some((_, Some(_))) = earlier {
        return Ok(Outcome::AlreadySent);
    }

    let years = by_year(moments_on(pool, day).await?, day);
    if years.is_empty() {
        return Ok(Outcome::NoPhotos);
    }
    let link = format!("{}/?memories={day}", state.config.frontend_origin);
    let newly_reached = push(state, day, &years, &link).await?;
    let to = recipients(pool, day).await?;
    if to.is_empty() {
        return Ok(match newly_reached {
            0 if earlier_pushes(pool, day).await? => Outcome::AlreadySent,
            0 => Outcome::NobodyToTell,
            people => Outcome::Sent { people },
        });
    }
    let text = message_text(pool, day, &years, &link).await?;

    let retry_key = match earlier {
        // LINE never confirmed the last try. With the same key it cannot arrive twice.
        Some((key, _)) => key,
        None => {
            let month = line
                .monthly_messages()
                .await
                .context("read the LINE quota")?;
            let spent: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(recipients), 0) FROM on_this_day_messages WHERE day LIKE ?",
            )
            .bind(format!("{}%", day.format("%Y-%m-")))
            .fetch_one(pool)
            .await?;
            if !fits(&month, spent, to.len() as i64, day) {
                return Ok(Outcome::KeptForNewPhotos);
            }
            let key = Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO on_this_day_messages (day, retry_key, recipients) VALUES (?, ?, ?)",
            )
            .bind(day.to_string())
            .bind(&key)
            .bind(to.len() as i64)
            .execute(pool)
            .await?;
            key
        }
    };

    match line.multicast_text(&to, &text, &retry_key).await? {
        Delivery::Accepted => {
            sqlx::query("UPDATE on_this_day_messages SET sent_at = ? WHERE day = ?")
                .bind(Utc::now().timestamp())
                .bind(day.to_string())
                .execute(pool)
                .await?;
            Ok(Outcome::Sent {
                people: to.len() + newly_reached,
            })
        }
        Delivery::Refused(reason) => {
            // Nobody got it, so the next try starts over.
            sqlx::query("DELETE FROM on_this_day_messages WHERE day = ?")
                .bind(day.to_string())
                .execute(pool)
                .await?;
            bail!("LINE refused the message: {reason}")
        }
    }
}

/// Whether a message to `people` leaves new photos what they need for the rest of the month.
fn fits(month: &MonthlyMessages, spent_on_memories: i64, people: i64, day: NaiveDate) -> bool {
    let Some(limit) = month.limit else {
        return true;
    };
    let days = i64::from(day.num_days_in_month());
    let today = i64::from(day.day());
    let share = limit / MEMORY_SHARE;
    let left = limit - month.used - people;

    spent_on_memories + people <= share
        // Spread over the month, not all used up in its first days.
        && spent_on_memories * days < share * today
        // Whatever new photos have used so far, their part of the days to come stays free.
        && left * days >= (limit - share) * (days - today + 1)
}

/// The photos and videos of one past year.
pub struct Year {
    pub year: i32,
    pub years_ago: i32,
    pub moments: Vec<MomentRow>,
}

/// Newest year first, and each day in the order it happened.
pub fn by_year(moments: Vec<MomentRow>, day: NaiveDate) -> Vec<Year> {
    let mut years: Vec<Year> = Vec::new();
    for moment in moments {
        let Some(taken) = DateTime::from_timestamp(moment.captured_at, 0) else {
            continue;
        };
        let year = in_japan(taken).year();
        match years.iter_mut().find(|y| y.year == year) {
            Some(y) => y.moments.push(moment),
            None => years.push(Year {
                year,
                years_ago: day.year() - year,
                moments: vec![moment],
            }),
        }
    }
    years.sort_by_key(|y| y.years_ago);
    years
}

/// What was taken on this date in earlier years, oldest first, in Japanese time.
///
/// A post without a known date carries the time it was posted in both columns. That is not a
/// memory, and neither is a date that only the file had, which can be a later copy, nor the one
/// that a camera writes when its clock was never set.
pub async fn moments_on(pool: &SqlitePool, day: NaiveDate) -> Result<Vec<MomentRow>, sqlx::Error> {
    // February 29 is remembered on the 28th when the year has no 29th.
    let leap_day = if (day.month(), day.day()) == (2, 28) && !day.leap_year() {
        "02-29"
    } else {
        ""
    };
    sqlx::query_as(
        "SELECT * FROM moments
         WHERE captured_at != created_at AND date_is_guess = 0
           AND strftime('%m-%d', captured_at, 'unixepoch', '+9 hours') IN (?, ?)
           AND CAST(strftime('%Y', captured_at, 'unixepoch', '+9 hours') AS INTEGER) < ?
           AND date(captured_at, 'unixepoch', '+9 hours') NOT IN ('1970-01-01', '1980-01-01')
         ORDER BY captured_at ASC, id ASC",
    )
    .bind(day.format("%m-%d").to_string())
    .bind(leap_day)
    .bind(day.year())
    .fetch_all(pool)
    .await
}

/// Sends the album's own notification to everybody who was not handled yet, and returns how many
/// it reached. These cost nothing, so they go out on every day with photos.
async fn push(state: &AppState, day: NaiveDate, years: &[Year], link: &str) -> Result<usize> {
    let pool = &state.db;
    let people: Vec<String> = sqlx::query_scalar(
        "SELECT m.id
         FROM subscriber_settings s
         JOIN members m ON m.id = s.member_id
         WHERE s.enabled = 1 AND s.notify_memories = 1 AND m.retired = 0 AND m.can_login = 1
           AND m.id NOT IN (SELECT member_id FROM on_this_day_pushes WHERE day = ?)",
    )
    .bind(day.to_string())
    .fetch_all(pool)
    .await?;
    let message = Message {
        title: format!("{}月{}日、あの日の思い出", day.month(), day.day()),
        body: format!(
            "過去の今日の{}があります。",
            count_label(years.iter().flat_map(|y| &y.moments))
        ),
        url: link.to_string(),
        tag: "memories".into(),
    };
    let reached = state.notifier.push.send_to(&people, &message).await?;
    for person in &people {
        sqlx::query("INSERT INTO on_this_day_pushes (day, member_id, reached) VALUES (?, ?, ?)")
            .bind(day.to_string())
            .bind(person)
            .bind(reached.contains(person))
            .execute(pool)
            .await?;
    }
    Ok(reached.len())
}

async fn earlier_pushes(pool: &SqlitePool, day: NaiveDate) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM on_this_day_pushes WHERE day = ? AND reached)")
        .bind(day.to_string())
        .fetch_one(pool)
        .await
}

/// Who gets the message on LINE.
async fn recipients(pool: &SqlitePool, day: NaiveDate) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT m.line_user_id
         FROM subscriber_settings s
         JOIN members m ON m.id = s.member_id
         WHERE s.enabled = 1 AND s.notify_line = 1 AND s.notify_memories = 1
           AND m.retired = 0 AND m.can_login = 1 AND m.line_user_id IS NOT NULL
           AND m.id NOT IN (SELECT member_id FROM on_this_day_pushes WHERE day = ? AND reached)
         ORDER BY m.sort_order ASC",
    )
    .bind(day.to_string())
    .fetch_all(pool)
    .await
}

async fn message_text(
    pool: &SqlitePool,
    day: NaiveDate,
    years: &[Year],
    link: &str,
) -> Result<String, sqlx::Error> {
    let mut parts = vec![format!(
        "{}月{}日、あの日の思い出です。",
        day.month(),
        day.day()
    )];
    for year in years.iter().take(MAX_YEARS) {
        let mut part = format!(
            "{}年前（{}年）の{}",
            year.years_ago,
            year.year,
            count_label(&year.moments)
        );
        // One of them stands for the year, if possible one that somebody wrote about.
        let captioned = year.moments.iter().find(|m| !m.caption.trim().is_empty());
        if let Some(moment) = captioned.or(year.moments.first()) {
            let names: Vec<String> = sqlx::query_scalar(
                "SELECT m.short_name FROM moment_people mp
                 JOIN members m ON m.id = mp.member_id
                 WHERE mp.moment_id = ? AND m.retired = 0
                 ORDER BY m.sort_key, m.sort_order, m.id",
            )
            .bind(&moment.id)
            .fetch_all(pool)
            .await?;
            let about = format!("{}{}", names.join("と"), quoted(&moment.caption));
            if !about.is_empty() {
                part = format!("{part}\n{about}");
            }
        }
        parts.push(part);
    }
    if years.len() > MAX_YEARS {
        parts.push(format!(
            "ほかに{}年分の思い出もあります。",
            years.len() - MAX_YEARS
        ));
    }
    parts.push(format!("アルバムで見る\n{link}"));
    Ok(parts.join("\n\n"))
}

fn count_label<'a>(moments: impl IntoIterator<Item = &'a MomentRow>) -> String {
    let (videos, photos): (Vec<_>, Vec<_>) =
        moments.into_iter().partition(|m| m.media_type == "video");
    let (photos, videos) = (photos.len(), videos.len());
    match (photos, videos) {
        (_, 0) => format!("写真{photos}枚"),
        (0, _) => format!("動画{videos}本"),
        _ => format!("写真{photos}枚と動画{videos}本"),
    }
}

fn quoted(caption: &str) -> String {
    let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
    if caption.is_empty() {
        String::new()
    } else if caption.chars().count() > MAX_CAPTION_CHARS {
        let start: String = caption.chars().take(MAX_CAPTION_CHARS).collect();
        format!("「{start}…」")
    } else {
        format!("「{caption}」")
    }
}

fn in_japan(time: DateTime<Utc>) -> DateTime<FixedOffset> {
    time.with_timezone(&FixedOffset::east_opt(JST_OFFSET_SECS).expect("valid offset"))
}

pub fn today() -> NaiveDate {
    in_japan(Utc::now()).date_naive()
}

/// The day a message may go out for at `now`, if it is the time of day for it.
fn day_to_send(now: DateTime<Utc>) -> Option<NaiveDate> {
    let now = in_japan(now);
    (SEND_HOUR..=LAST_SEND_HOUR)
        .contains(&now.hour())
        .then(|| now.date_naive())
}

fn next_send_time(now: DateTime<Utc>) -> DateTime<Utc> {
    let local = in_japan(now);
    let mut day = local.date_naive();
    if local.hour() >= SEND_HOUR {
        day += TimeDelta::days(1);
    }
    let midnight = day.and_hms_opt(0, 0, 0).expect("valid time").and_utc();
    midnight - TimeDelta::seconds(JST_OFFSET_SECS.into()) + TimeDelta::hours(SEND_HOUR.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(utc: &str) -> DateTime<Utc> {
        utc.parse().unwrap()
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn goes_out_from_nine_in_the_morning_in_japan_and_never_at_night() {
        assert_eq!(day_to_send(at("2026-12-28T23:59:59Z")), None);
        assert_eq!(
            day_to_send(at("2026-12-29T00:00:00Z")),
            Some(day("2026-12-29"))
        );
        assert_eq!(
            day_to_send(at("2026-12-29T10:59:59Z")),
            Some(day("2026-12-29"))
        );
        assert_eq!(day_to_send(at("2026-12-29T11:00:00Z")), None);

        let nine = at("2026-12-29T00:00:00Z");
        assert_eq!(next_send_time(at("2026-12-28T15:30:00Z")), nine);
        assert_eq!(next_send_time(at("2026-12-28T23:59:59Z")), nine);
        assert_eq!(next_send_time(nine), nine + TimeDelta::days(1));
    }

    /// Every day has photos. Returns what memories and new photos got, and the days with a memory.
    fn month(first: &str, people: i64, new_photos: impl Fn(u32) -> i64) -> (i64, i64, Vec<u32>) {
        let limit = 200;
        let (mut memories, mut new, mut days) = (0, 0, Vec::new());
        for date in day(first)
            .iter_days()
            .take_while(|d| d.month() == day(first).month())
        {
            let month = MonthlyMessages {
                limit: Some(limit),
                used: memories + new,
            };
            if fits(&month, memories, people, date) {
                memories += people;
                days.push(date.day());
            }
            new += (new_photos(date.day()) * people).min(limit - memories - new);
        }
        (memories, new, days)
    }

    #[test]
    fn memories_get_a_quarter_of_the_month_spread_over_it() {
        let (memories, _, days) = month("2026-12-01", 5, |_| 0);
        assert_eq!(memories, 50);
        assert_eq!(days, [1, 4, 7, 10, 13, 16, 19, 22, 25, 28]);

        // One new photo a day still reaches everybody.
        let (memories, new, _) = month("2026-12-01", 5, |_| 1);
        assert_eq!(new, 31 * 5);
        assert!(memories > 0);
    }

    #[test]
    fn memories_step_back_when_new_photos_need_the_messages() {
        // 25 posts on the first two days, then one a day: more than the even pace.
        let (memories, _, days) = month("2026-12-01", 5, |d| if d <= 2 { 12 } else { 1 });
        assert_eq!((memories, days), (5, vec![1]));

        let used_up = MonthlyMessages {
            limit: Some(200),
            used: 200,
        };
        assert!(!fits(&used_up, 0, 1, day("2026-12-31")));
    }

    #[test]
    fn a_plan_without_a_limit_needs_no_saving() {
        let month = MonthlyMessages {
            limit: None,
            used: 9999,
        };
        assert!(fits(&month, 500, 5, day("2026-12-01")));
    }

    #[test]
    fn long_captions_are_cut_and_stay_on_one_line() {
        assert_eq!(quoted("はじめての\n雪だるま"), "「はじめての 雪だるま」");
        assert_eq!(quoted("  "), "");
        let long = quoted(&"雪".repeat(41));
        assert_eq!(long, format!("「{}…」", "雪".repeat(40)));
    }
}
