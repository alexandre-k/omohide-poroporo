//! The daily copy of the database: what is stored in Google Drive, and an album restored from it.

use axum::{
    Router,
    body::{Body, Bytes},
    http::{StatusCode, header},
};
use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::SqlitePool;

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, Fault, start_fake_drive},
};
use crate::{
    backup::{self, Outcome},
    db,
    state::AppState,
    storage::gdrive::GDriveStorage,
};

const FOLDER: &str = "おもひでぽろぽろ/アプリ用データ/データベースのバックアップ";

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

async fn album() -> (String, Drive, AppState) {
    let (base, drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    (base, drive, state)
}

async fn back_up(state: &AppState, on: &str) -> anyhow::Result<Outcome> {
    backup::run(&state.db, state.storage.backup_store().unwrap(), day(on)).await
}

fn saved(name: &str, removed: usize) -> Outcome {
    let name = name.to_string();
    Outcome::Saved { name, removed }
}

/// The names in the backup folder.
fn copies(drive: &Drive) -> Vec<String> {
    let files = drive.lock().files();
    let names = files.iter().filter_map(|f| f.strip_prefix(FOLDER));
    names.map(|n| n[1..].to_string()).collect()
}

fn content(drive: &Drive, name: &str) -> Bytes {
    let drive = drive.lock();
    drive.nodes[&drive.id_at(&format!("{FOLDER}/{name}"))]
        .content
        .clone()
}

fn contains(data: &[u8], text: &str) -> bool {
    data.windows(text.len()).any(|w| w == text.as_bytes())
}

async fn post_photo(app: &Router, cookie: &str, photo: &'static str, caption: &str) -> Value {
    let init = json!({ "mime_type": "image/jpeg", "media_type": "photo" });
    let req = request("POST", "/api/uploads/init", cookie);
    let init = json_of(call(app, req, Body::from(init.to_string())).await).await;
    let req = request("PUT", init["media"]["upload_url"].as_str().unwrap(), cookie)
        .header(header::CONTENT_LENGTH, photo.len());
    json_of(call(app, req, Body::from(photo)).await).await;
    let commit = json!({
        "upload_id": init["upload_id"], "people": ["sora", "taro"], "caption": caption,
        "notify_subscribers": false,
    });
    let req = request("POST", "/api/moments", cookie);
    json_of(call(app, req, Body::from(commit.to_string())).await).await
}

/// An album whose database is a downloaded copy, started the way the server starts.
async fn restore(base: &str, copy: Bytes) -> AppState {
    let mut state = test_state(base, None).await;
    let file = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    std::fs::write(&file, copy).unwrap();
    let url = format!("sqlite://{}?mode=rwc", file.display());
    state.db = db::init_pool(&url, state.config.family_members.as_deref())
        .await
        .unwrap();
    let cfg = state.config.gdrive.clone().unwrap();
    let storage = GDriveStorage::new(cfg, state.http.clone(), state.db.clone());
    state.storage = std::sync::Arc::new(storage.with_base_url(base));
    state
}

#[tokio::test]
async fn an_album_restored_from_the_copy_has_its_captions_tags_and_photos() {
    let (base, drive, state) = album().await;
    let cookie = session_cookie(&state, None, "U1").await;
    let app = build_router(state.clone());
    let join = json!({ "invite_code": super::test_app::INVITE_CODE, "member_id": "hanako" });
    let req = request("POST", "/api/auth/join", &cookie);
    let joined = call(&app, req, Body::from(join.to_string())).await;
    assert_eq!(joined.status(), StatusCode::OK);
    let moment = post_photo(&app, &cookie, "the photo", "初めての海").await;
    state.storage.sync_album().await.unwrap();

    assert_eq!(
        back_up(&state, "2026-12-29").await.unwrap(),
        saved("omohide-2026-12-29.db", 0)
    );
    // Neither is in the copy: one is posted later, and the login was only good on the old server.
    post_photo(&app, &cookie, "a later photo", "later").await;
    let before = drive.lock().tree();

    let restored = restore(&base, content(&drive, "omohide-2026-12-29.db")).await;
    let app = build_router(restored.clone());
    let me = call(&app, request("GET", "/api/moments", &cookie), Body::empty()).await;
    assert_eq!(me.status(), StatusCode::UNAUTHORIZED);

    // Logging in with LINE finds the member without the invite code.
    let member = db::get_member_by_line_id(&restored.db, "U1").await.unwrap();
    assert_eq!(member.unwrap().id, "hanako");
    let cookie = session_cookie(&restored, Some("hanako"), "U1").await;
    let feed = call(&app, request("GET", "/api/moments", &cookie), Body::empty()).await;
    let feed = text_of(feed).await;
    assert!(feed.contains("初めての海") && !feed.contains("later"));
    let media = format!("/api/media/{}", moment["id"].as_str().unwrap());
    let photo = call(&app, request("GET", &media, &cookie), Body::empty()).await;
    assert_eq!(text_of(photo).await, "the photo");

    // The restored album goes on in the same folders, for photos and for copies.
    restored.storage.sync_album().await.unwrap();
    assert_eq!(drive.lock().tree(), before);
    back_up(&restored, "2026-12-30").await.unwrap();
    assert_eq!(
        copies(&drive),
        ["omohide-2026-12-29.db", "omohide-2026-12-30.db"]
    );
}

#[tokio::test]
async fn one_copy_a_day_however_often_the_server_starts() {
    let (base, drive, state) = album().await;
    let stored = Outcome::AlreadyStored {
        name: "omohide-2026-12-29.db".into(),
    };
    back_up(&state, "2026-12-29").await.unwrap();
    assert_eq!(back_up(&state, "2026-12-29").await.unwrap(), stored);
    let restarted = restore(&base, content(&drive, "omohide-2026-12-29.db")).await;
    assert_eq!(back_up(&restarted, "2026-12-29").await.unwrap(), stored);
    assert_eq!(copies(&drive), ["omohide-2026-12-29.db"]);
}

#[tokio::test]
async fn the_copy_is_complete_while_others_write_and_holds_no_login() {
    let (_, drive, state) = album().await;
    let token = session_cookie(&state, Some("hanako"), "U-session-only").await;
    let hashes: Vec<String> = sqlx::query_scalar("SELECT id_hash FROM sessions")
        .fetch_all(&state.db)
        .await
        .unwrap();

    let writer = tokio::spawn({
        let db = state.db.clone();
        async move {
            for i in 0..300 {
                let mut tx = db.begin().await.unwrap();
                for side in ["a", "b"] {
                    sqlx::query(
                        "INSERT INTO share_links (token, scope, target_ids_json, created_by, created_at)
                         VALUES (?, 'album', '[]', 'hanako', 1)",
                    )
                    .bind(format!("{side}{i}"))
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                }
                tx.commit().await.unwrap();
            }
        }
    });
    for d in ["2026-12-27", "2026-12-28", "2026-12-29"] {
        back_up(&state, d).await.unwrap();
    }
    writer.await.unwrap();

    for name in copies(&drive) {
        let copy = content(&drive, &name);
        assert!(!contains(&copy, "U-session-only") && !contains(&copy, &token));
        assert!(!hashes.iter().any(|h| contains(&copy, h)));
        // A single file: nothing is left behind in a write-ahead log.
        let file = std::env::temp_dir().join(format!("copy-{}.db", uuid::Uuid::new_v4()));
        std::fs::write(&file, &copy).unwrap();
        let db = SqlitePool::connect(&format!("sqlite://{}", file.display()))
            .await
            .unwrap();
        let halves: i64 = sqlx::query_scalar("SELECT COUNT(*) % 2 FROM share_links")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(halves, 0, "a half-written change is in {name}");
    }
    let live = state.db.connect_options();
    let folder = live.get_filename().parent().unwrap().read_dir().unwrap();
    let own = live.get_filename().file_name().unwrap().to_str().unwrap();
    let left: Vec<_> = folder
        .filter_map(|f| f.unwrap().file_name().into_string().ok())
        .filter(|f| f.starts_with(own) && f.contains("backup-tmp"))
        .collect();
    assert_eq!(left, Vec::<String>::new());
}

#[tokio::test]
async fn a_damaged_or_failed_upload_leaves_no_copy_and_removes_nothing() {
    let (_, drive, state) = album().await;
    let days: Vec<String> = day("2026-10-01")
        .iter_days()
        .take(40)
        .map(|d| d.to_string())
        .collect();
    for d in &days {
        back_up(&state, d).await.unwrap();
    }
    // 30 days, and the first of the month before them.
    let good = copies(&drive);
    assert_eq!(good.len(), 31);
    assert_eq!(good[0], "omohide-2026-10-01.db");
    assert_eq!(good[1], "omohide-2026-10-11.db");

    drive.lock().spoil_uploads = true;
    let error = back_up(&state, "2026-11-10").await.unwrap_err();
    assert!(format!("{error:#}").contains("differs from the original"));
    drive.lock().spoil_uploads = false;
    drive.lock().fault = Some(Fault::Refuse);
    back_up(&state, "2026-11-10").await.unwrap_err();
    drive.lock().fault = None;
    assert_eq!(copies(&drive), good);

    // The bytes arrived but nobody compared them, so it is not a copy yet.
    drive.lock().lose_upload_answer = true;
    back_up(&state, "2026-11-10").await.unwrap_err();
    drive.lock().lose_upload_answer = false;
    assert!(copies(&drive).contains(&"omohide-2026-11-10.db.unchecked".to_string()));

    // The next try succeeds and tidies up.
    assert_eq!(
        back_up(&state, "2026-11-10").await.unwrap(),
        saved("omohide-2026-11-10.db", 1)
    );
    assert_eq!(copies(&drive).len(), 31);
    assert!(!copies(&drive).iter().any(|n| n.contains("unchecked")));
}

#[tokio::test]
async fn clearing_out_touches_only_the_copies_the_app_made() {
    let (_, drive, state) = album().await;
    back_up(&state, "2020-01-01").await.unwrap();
    {
        // Looks like a copy but does not have the app's mark, and one that someone set aside.
        let mut drive = drive.lock();
        let folder = drive.id_at(FOLDER);
        drive.add("omohide-2020-01-02.db", "x", &folder);
    }
    back_up(&state, "2020-01-03").await.unwrap();
    {
        let mut drive = drive.lock();
        let aside = drive.id_at(&format!("{FOLDER}/omohide-2020-01-03.db"));
        drive.nodes.get_mut(&aside).unwrap().parent = "root".into();
    }
    back_up(&state, "2020-01-04").await.unwrap();
    for d in day("2026-10-01").iter_days().take(40) {
        back_up(&state, &d.to_string()).await.unwrap();
    }
    let left = copies(&drive);
    assert!(left.contains(&"omohide-2020-01-01.db".to_string())); // first of its month
    assert!(left.contains(&"omohide-2020-01-02.db".to_string()));
    assert!(!left.contains(&"omohide-2020-01-04.db".to_string()));
    drive.lock().id_at("omohide-2020-01-03.db");
}

#[tokio::test]
async fn sharing_the_album_folder_does_not_open_the_copies() {
    let (_, drive, state) = album().await;
    let share_album = |on: bool| {
        let mut drive = drive.lock();
        let album = drive.id_at("おもひでぽろぽろ");
        drive.nodes.get_mut(&album).unwrap().shared = on;
    };
    back_up(&state, "2026-12-28").await.unwrap();
    share_album(true);
    back_up(&state, "2026-12-29").await.unwrap();
    {
        let drive = drive.lock();
        for name in ["omohide-2026-12-28.db", "omohide-2026-12-29.db"] {
            assert!(!drive.is_open_to_others(&drive.id_at(&format!("{FOLDER}/{name}"))));
        }
        assert!(drive.is_open_to_others(&drive.id_at("おもひでぽろぽろ/アプリ用データ")));
    }

    // If Drive cannot keep the folder closed, copies are stored only while nobody can see them.
    {
        let mut drive = drive.lock();
        drive.cannot_limit = true;
        let folder = drive.id_at(FOLDER);
        drive.nodes.get_mut(&folder).unwrap().limited = false;
    }
    let error = back_up(&state, "2026-12-30").await.unwrap_err();
    assert!(format!("{error:#}").contains("shared with others"));
    assert_eq!(copies(&drive).len(), 2);
    share_album(false);
    back_up(&state, "2026-12-30").await.unwrap();
    assert_eq!(copies(&drive).len(), 3);
}

#[tokio::test]
async fn the_app_cannot_serve_a_copy() {
    let (_, drive, state) = album().await;
    back_up(&state, "2026-12-29").await.unwrap();
    let id = drive
        .lock()
        .id_at(&format!("{FOLDER}/omohide-2026-12-29.db"));
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let visitor = session_cookie(&state, Some("taro"), "U-visitor").await;
    let app = build_router(state);
    let share = json!({ "scope": "moment", "target_ids": [id] });
    let req = request("POST", "/api/shares", &cookie);
    let share = json_of(call(&app, req, Body::from(share.to_string())).await).await;
    let token = share["token"].as_str().unwrap();
    let shared = format!("/api/s/{token}");
    let shared = json_of(call(&app, request("GET", &shared, &visitor), Body::empty()).await).await;
    assert_eq!(shared["moments"], json!([]));
    for (uri, cookie) in [
        (format!("/api/media/{id}"), cookie.as_str()),
        (format!("/api/media/{id}?share={token}"), visitor.as_str()),
    ] {
        let res = call(&app, request("GET", &uri, cookie), Body::empty()).await;
        assert!(res.status().is_client_error(), "{}", res.status());
    }
}
