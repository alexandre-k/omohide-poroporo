//! What owners hear on LINE and see in the album when something stays broken, with a fake Google
//! Drive and a fake LINE.

use std::sync::{Arc, Mutex};

use axum::{body::Body, http::StatusCode};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_bot::{Line, fake_line},
    test_drive::{Drive, Fault, start_fake_drive},
};
use crate::{
    backup, db,
    problems::{Space, Watch},
    state::AppState,
    storage::gdrive::GDriveStorage,
};

const GB: u64 = 1_000_000_000;

struct Album {
    base: String,
    drive: Drive,
    line: Line,
    state: AppState,
    watch: Watch,
    disk: Arc<Mutex<Space>>,
    now: DateTime<Utc>,
}

impl Album {
    /// Hanako is an owner and has joined with LINE, as has Taro, who is not an owner. It is
    /// December 29 in Japan, with that day's backup stored, at the hour given.
    async fn at(hour: u32) -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        for (id, line_id) in [("hanako", "U-hanako"), ("taro", "U-taro")] {
            assert_eq!(
                db::claim_member(&state.db, id, line_id, "").await.unwrap(),
                db::Claim::Done
            );
        }
        let disk = Arc::new(Mutex::new(Space {
            free: 50 * GB,
            total: 100 * GB,
        }));
        let (line, client) = fake_line().await;
        let watch = Watch::new(state.clone(), Some(client), seen(&disk));
        let now = format!("2026-12-29T{hour:02}:00:00+09:00");
        let album = Album {
            base,
            drive,
            line,
            state,
            watch,
            disk,
            now: now.parse().unwrap(),
        };
        album.back_up().await;
        album
    }

    async fn back_up(&self) {
        let store = self.state.storage.backup_store().unwrap();
        let day = backup::backup_day(self.now);
        backup::run(&self.state.db, store, day).await.unwrap();
    }

    /// A new process on the same database. Nothing kept in memory survives.
    async fn restart(&mut self) {
        let gdrive = self.state.config.gdrive.clone().unwrap();
        let storage = GDriveStorage::new(gdrive, self.state.http.clone(), self.state.db.clone());
        self.state.storage = Arc::new(storage.with_base_url(&self.base));
        let line = self.watch.line.take();
        self.watch = Watch::new(self.state.clone(), line, seen(&self.disk));
    }

    /// Lets time pass, with a check every ten minutes as on the server.
    async fn pass(&mut self, minutes: i64) {
        for _ in 0..minutes / 10 {
            self.now += TimeDelta::minutes(10);
            self.watch.check(self.now).await.unwrap();
        }
    }

    /// First lines of everything LINE delivered, and who got it.
    fn heard(&self) -> Vec<(String, Vec<String>)> {
        let line = self.line.lock().unwrap();
        let first = |text: &str| text.lines().next().unwrap().to_string();
        line.sent
            .iter()
            .map(|(_, to, text)| (first(text), to.clone()))
            .collect()
    }

    fn titles(&self) -> Vec<String> {
        self.heard().into_iter().map(|(title, _)| title).collect()
    }

    /// What the album shows to a member.
    async fn shown_to(&self, member: &str) -> Vec<String> {
        let cookie = session_cookie(&self.state, Some(member), &format!("U-{member}")).await;
        let app = build_router(self.state.clone());
        let res = call(
            &app,
            request("GET", "/api/problems", &cookie),
            Body::empty(),
        )
        .await;
        let list = json_of(res).await;
        let title = |p: &Value| p["title"].as_str().unwrap().to_string();
        list.as_array().unwrap().iter().map(title).collect()
    }
}

fn seen(disk: &Arc<Mutex<Space>>) -> Box<dyn Fn() -> Option<Space> + Send + Sync> {
    let disk = disk.clone();
    Box::new(move || Some(*disk.lock().unwrap()))
}

const CUT_OFF: &str = "【おもひでぽろぽろ】Google Driveとの接続が切れました";
const CONNECTED: &str = "【おもひでぽろぽろ】Google Driveとの接続が戻りました";
const NO_BACKUP: &str = "【おもひでぽろぽろ】毎日のバックアップが保存できていません";
const BACKED_UP: &str = "【おもひでぽろぽろ】毎日のバックアップが保存できるようになりました";

#[tokio::test]
async fn a_revoked_google_token_is_told_once_to_owners_and_once_when_it_works_again() {
    let mut album = Album::at(10).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(60).await;
    album.restart().await;
    album.pass(300).await;
    assert_eq!(
        album.heard(),
        [(CUT_OFF.to_string(), vec!["U-hanako".to_string()])]
    );
    assert_eq!(
        album.line.lock().unwrap().sent[0].2,
        "【おもひでぽろぽろ】Google Driveとの接続が切れました\n\n\
         12月29日 10:10ごろから、Googleがアルバムからの接続を受け付けていません。\n\n\
         つながるまで、写真や動画を見ることも追加することもできず、毎日のバックアップも止まります。\
         Google Driveにある写真や動画は消えていません。\n\n\
         【直し方】\n\
         Googleのトークンを新しく作り、サーバーの設定にあるGDRIVE_REFRESH_TOKENを入れ替えてください。\n\
         https://github.com/alexandre-k/omohide-poroporo/blob/main/README.ja.md#when-something-breaks"
    );
    assert_eq!(album.shown_to("hanako").await.len(), 1);

    album.drive.lock().token_revoked = false;
    album.pass(30).await;
    album.restart().await;
    album.pass(120).await;
    assert_eq!(album.titles(), [CUT_OFF, CONNECTED]);
    assert_eq!(album.heard()[1].1, ["U-hanako"]);
    assert!(album.shown_to("hanako").await.is_empty());
}

#[tokio::test]
async fn a_short_outage_is_not_worth_a_message() {
    let mut album = Album::at(10).await;
    for _ in 0..4 {
        album.drive.lock().fault = Some(Fault::Refuse);
        album.pass(170).await;
        assert!(album.shown_to("hanako").await.is_empty());
        album.drive.lock().fault = None;
        album.pass(10).await;
    }
    assert!(album.heard().is_empty());

    album.drive.lock().fault = Some(Fault::Refuse);
    album.pass(190).await;
    // 22:00 by now, so LINE waits, but the album does not.
    let title = "Google Driveにつながりません";
    assert_eq!(album.shown_to("hanako").await, [title]);
}

#[tokio::test]
async fn an_outage_that_turns_out_to_need_a_new_token_is_told_as_that() {
    let mut album = Album::at(9).await;
    album.drive.lock().fault = Some(Fault::Refuse);
    album.pass(200).await;
    let outage = "【おもひでぽろぽろ】Google Driveにつながりません";
    assert_eq!(album.titles(), [outage]);

    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(30).await;
    assert_eq!(album.titles(), [outage, CUT_OFF]);

    // Back to the milder one: nothing new to do.
    album.drive.lock().token_revoked = false;
    album.pass(300).await;
    assert_eq!(album.titles(), [outage, CUT_OFF]);

    album.drive.lock().fault = None;
    album.pass(10).await;
    assert_eq!(album.titles(), [outage, CUT_OFF, CONNECTED]);
}

#[tokio::test]
async fn a_missing_backup_is_told_after_a_night_of_failed_tries() {
    let mut album = Album::at(23).await;
    // 08:50 the next morning. The copy was due at 03:00.
    album.pass(590).await;
    assert!(album.heard().is_empty());
    album.pass(20).await;
    assert_eq!(album.titles(), [NO_BACKUP]);
    // Two more nights without one are the same problem.
    album.pass(48 * 60).await;
    assert_eq!(album.titles(), [NO_BACKUP]);

    album.back_up().await;
    album.pass(20).await;
    assert_eq!(album.titles(), [NO_BACKUP, BACKED_UP]);
}

#[tokio::test]
async fn a_backup_that_only_waits_for_google_drive_is_not_a_second_problem() {
    let mut album = Album::at(23).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(20 * 60).await;
    assert_eq!(album.titles(), [CUT_OFF]);

    // The backup gets its time to catch up once Drive is back.
    album.drive.lock().token_revoked = false;
    album.pass(50).await;
    album.back_up().await;
    album.pass(60).await;
    album.now += TimeDelta::hours(10);
    album.pass(10).await;
    assert_eq!(album.titles(), [CUT_OFF, CONNECTED]);
}

#[tokio::test]
async fn messages_wait_for_the_morning_and_are_dropped_if_it_works_by_then() {
    let mut album = Album::at(21).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(10 * 60).await;
    assert!(album.heard().is_empty());
    assert_eq!(album.shown_to("hanako").await.len(), 1);
    album.pass(60).await;
    assert_eq!(album.titles(), [CUT_OFF]);

    let mut album = Album::at(21).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(5 * 60).await;
    album.drive.lock().token_revoked = false;
    album.pass(60).await;
    album.back_up().await;
    album.pass(8 * 60).await;
    assert!(album.heard().is_empty());
}

#[tokio::test]
async fn a_lost_answer_from_line_sends_nothing_twice() {
    let mut album = Album::at(10).await;
    album.drive.lock().token_revoked = true;
    album.line.lock().unwrap().lose_answer = true;
    album.restart().await;
    album.pass(60).await;
    album.restart().await;
    album.pass(60).await;
    assert_eq!(album.titles(), [CUT_OFF]);

    // LINE never said so, but the alert arrived. So the all-clear has to follow.
    album.drive.lock().token_revoked = false;
    album.pass(60).await;
    album.line.lock().unwrap().lose_answer = false;
    album.pass(60).await;
    assert_eq!(album.titles(), [CUT_OFF, CONNECTED]);
}

#[tokio::test]
async fn a_problem_that_returns_before_the_all_clear_went_out_stays_one_problem() {
    let mut album = Album::at(18).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(170).await;
    assert_eq!(album.titles(), [CUT_OFF]);
    // Works for a while in the evening, too late for a message.
    album.now += TimeDelta::minutes(20);
    album.drive.lock().token_revoked = false;
    album.pass(30).await;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(12 * 60).await;
    assert_eq!(album.titles(), [CUT_OFF]);
    assert_eq!(album.shown_to("hanako").await.len(), 1);
}

#[tokio::test]
async fn when_the_months_messages_are_used_up_the_album_shows_it_to_owners_only() {
    let mut album = Album::at(10).await;
    album.line.lock().unwrap().used = 200;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(60).await;
    assert!(album.heard().is_empty());
    assert_eq!(
        album.shown_to("hanako").await,
        [
            "今月LINEで送れる数を使い切りました",
            "Google Driveとの接続が切れました"
        ]
    );
    assert!(album.shown_to("taro").await.is_empty());
    let app = build_router(album.state.clone());
    let stranger = call(&app, request("GET", "/api/problems", ""), Body::empty()).await;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);

    // A new month.
    album.line.lock().unwrap().used = 0;
    album.pass(60).await;
    assert_eq!(album.titles(), [CUT_OFF]);
    assert_eq!(
        album.shown_to("hanako").await,
        ["Google Driveとの接続が切れました"]
    );
}

#[tokio::test]
async fn a_used_up_month_is_no_problem_once_nobody_needs_line() {
    let mut album = Album::at(10).await;
    album.line.lock().unwrap().used = 200;
    album.pass(10).await;
    assert_eq!(album.shown_to("hanako").await.len(), 1);

    // Both get the album's own notifications now.
    let key = album.state.notifier.push.public_key().to_string();
    for member in ["hanako", "taro"] {
        session_cookie(&album.state, Some(member), &format!("U-{member}")).await;
        sqlx::query(
            "INSERT INTO push_subscriptions (id, session_id, member_id, endpoint, p256dh, auth, server_key, unconfirmed_since)
             SELECT ?1, id_hash, ?1, ?1, '', '', ?2, NULL FROM sessions WHERE member_id = ?1 LIMIT 1",
        )
        .bind(member)
        .bind(&key)
        .execute(&album.state.db)
        .await
        .unwrap();
    }
    album.pass(10).await;
    assert!(album.shown_to("hanako").await.is_empty());
}

#[tokio::test]
async fn trouble_with_line_itself_shows_in_the_album() {
    let mut album = Album::at(10).await;
    album.line.lock().unwrap().token_revoked = true;
    album.pass(30).await;
    assert_eq!(
        album.shown_to("hanako").await,
        ["LINEでお知らせを送れません"]
    );
    album.line.lock().unwrap().token_revoked = false;
    album.pass(10).await;
    assert!(album.shown_to("hanako").await.is_empty());

    album.line.lock().unwrap().not_friends = vec!["U-hanako".into()];
    album.pass(80).await;
    assert_eq!(
        album.shown_to("hanako").await,
        ["LINEのお知らせが届かない管理者がいます"]
    );
    // Someone else's choice is not a problem.
    album.line.lock().unwrap().not_friends = vec!["U-taro".into()];
    album.pass(80).await;
    assert!(album.shown_to("hanako").await.is_empty());
    assert!(album.heard().is_empty());
}

#[tokio::test]
async fn space_running_out_is_told_before_it_is_gone() {
    let mut album = Album::at(9).await;
    album.disk.lock().unwrap().free = GB / 2;
    album.drive.lock().space = Some((100 * GB, 96 * GB));
    album.pass(80).await;
    let (disk, drive) = (
        "【おもひでぽろぽろ】サーバーの空き容量が残りわずかです",
        "【おもひでぽろぽろ】Google Driveの空き容量が残りわずかです",
    );
    assert_eq!(album.titles(), [disk, drive]);

    // Just above the line is not solved yet, or every photo could bring a message.
    album.disk.lock().unwrap().free = GB + GB / 10;
    album.drive.lock().space = Some((100 * GB, 94 * GB));
    album.pass(30).await;
    assert_eq!(album.titles().len(), 2);

    album.disk.lock().unwrap().free = 20 * GB;
    album.drive.lock().space = Some((100 * GB, 50 * GB));
    album.pass(30).await;
    assert_eq!(
        album.titles()[2..],
        [
            "【おもひでぽろぽろ】サーバーの空き容量が戻りました",
            "【おもひでぽろぽろ】Google Driveの空き容量が戻りました"
        ]
    );
}

#[tokio::test]
async fn a_small_disk_or_a_drive_without_a_limit_is_not_a_problem() {
    let mut album = Album::at(9).await;
    // A volume of 1 GB, as in deploy/k3s.
    *album.disk.lock().unwrap() = Space {
        free: GB * 9 / 10,
        total: GB,
    };
    album.drive.lock().space = None;
    album.pass(120).await;
    assert!(album.shown_to("hanako").await.is_empty());
}

#[tokio::test]
async fn time_the_server_was_off_does_not_count_as_broken() {
    let mut album = Album::at(9).await;
    album.drive.lock().fault = Some(Fault::Refuse);
    album.pass(10).await;
    album.now += TimeDelta::hours(8);
    album.restart().await;
    album.pass(60).await;
    assert!(album.shown_to("hanako").await.is_empty());
}

#[tokio::test]
async fn an_owner_who_has_not_joined_yet_hears_of_it_after_joining() {
    let mut album = Album::at(10).await;
    sqlx::query("UPDATE members SET line_user_id = NULL WHERE id = 'hanako'")
        .execute(&album.state.db)
        .await
        .unwrap();
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(60).await;
    assert!(album.heard().is_empty());
    let db = &album.state.db;
    assert_eq!(
        db::claim_member(db, "hanako", "U-hanako", "")
            .await
            .unwrap(),
        db::Claim::Done
    );
    album.pass(20).await;
    assert_eq!(album.titles(), [CUT_OFF]);
}

#[tokio::test]
async fn without_line_messages_the_album_still_shows_it() {
    let mut album = Album::at(10).await;
    album.watch.line = None;
    album.drive.lock().token_revoked = true;
    album.restart().await;
    album.pass(60).await;
    assert_eq!(album.shown_to("hanako").await.len(), 1);
    let cookie = session_cookie(&album.state, Some("hanako"), "U-hanako").await;
    let app = build_router(album.state.clone());
    let res = call(
        &app,
        request("GET", "/api/problems", &cookie),
        Body::empty(),
    )
    .await;
    let shown = json_of(res).await[0].clone();
    assert_eq!(
        shown,
        json!({
            "id": "drive",
            "title": "Google Driveとの接続が切れました",
            "happened": "12月29日 10:10ごろから、Googleがアルバムからの接続を受け付けていません。",
            "means": "つながるまで、写真や動画を見ることも追加することもできず、毎日のバックアップも止まります。\
                      Google Driveにある写真や動画は消えていません。",
            "fix": "Googleのトークンを新しく作り、サーバーの設定にあるGDRIVE_REFRESH_TOKENを入れ替えてください。",
            "help_url": "https://github.com/alexandre-k/omohide-poroporo/blob/main/README.ja.md#when-something-breaks",
        })
    );
}
