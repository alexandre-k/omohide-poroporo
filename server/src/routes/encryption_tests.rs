//! An album whose files in Google Drive open only with its key.

use std::{io::Read, sync::Arc};

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{TryStreamExt, stream};
use serde_json::{Value, json};
use sqlx::SqlitePool;

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::{Drive, start_fake_drive},
};
use crate::{
    backup,
    encryption::{
        Keyring, PayloadKey, Seal,
        pieces::{self, PIECE},
        tests::{TEST_KEY, content, new_key},
    },
    state::AppState,
    storage::{FileEncryption, gdrive::GDriveStorage},
};

const BACKUPS: &str = "おもひでぽろぽろ/アプリ用データ/データベースのバックアップ";

struct Album {
    base: String,
    drive: Drive,
    state: AppState,
    app: Router,
    cookie: String,
}

/// The server as it is after a start with this key and database.
fn server(base: &str, state: &AppState, db: &SqlitePool, key: Option<&str>) -> GDriveStorage {
    let mut cfg = state.config.gdrive.clone().unwrap();
    cfg.encryption_keys = key.map(|k| Arc::new(Keyring::parse(k).unwrap()));
    GDriveStorage::new(cfg, state.http.clone(), db.clone()).with_base_url(base)
}

impl Album {
    async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let mut state = test_state(&base, None).await;
        state.storage = Arc::new(server(&base, &state, &state.db, Some(TEST_KEY)));
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        Album {
            app: build_router(state.clone()),
            base,
            drive,
            state,
            cookie,
        }
    }

    async fn encrypted() -> Self {
        let album = Album::new().await;
        album.change(json!({ "enabled": true })).await;
        album
    }

    fn encryption(&self) -> &dyn FileEncryption {
        self.state.storage.encryption().unwrap()
    }

    async fn change(&self, change: Value) -> Value {
        let req = request("PATCH", "/api/encryption", &self.cookie);
        json_of(call(&self.app, req, change.to_string().into()).await).await
    }

    async fn status(&self) -> Value {
        let req = request("GET", "/api/encryption", &self.cookie);
        json_of(call(&self.app, req, Body::empty()).await).await
    }

    async fn post(&self, uri: &str, body: Value) -> axum::response::Response {
        let req = request("POST", uri, &self.cookie);
        call(&self.app, req, body.to_string().into()).await
    }

    async fn init(&self, size: usize, can_encrypt: bool) -> Value {
        let init = json!({
            "mime_type": "video/mp4", "media_type": "video", "size_bytes": size,
            "thumb_mime_type": "image/jpeg", "can_encrypt": can_encrypt,
        });
        json_of(self.post("/api/uploads/init", init).await).await
    }

    async fn put(&self, url: &Value, data: Vec<u8>) {
        let put = request("PUT", url.as_str().unwrap(), &self.cookie)
            .header(header::CONTENT_LENGTH, data.len());
        json_of(call(&self.app, put, data.into()).await).await;
    }

    /// Part of a file, sent from the page to Drive.
    async fn send(&self, url: &Value, file: &[u8], from: usize, to: usize) -> u16 {
        let range = format!("bytes {from}-{}/{}", to - 1, file.len());
        let put = self.state.http.put(url.as_str().unwrap());
        let put = put
            .header(header::ORIGIN, "https://album.test")
            .header(header::CONTENT_RANGE, range);
        let sent = put.body(file[from..to].to_vec()).send().await.unwrap();
        sent.status().as_u16()
    }

    async fn commit(&self, init: &Value, people: Value) -> axum::response::Response {
        let commit = json!({
            "upload_id": init["upload_id"], "people": people, "caption": "",
            "notify_subscribers": false, "md5": "the md5",
        });
        self.post("/api/moments", commit).await
    }

    /// Posts a video with a preview through the server.
    async fn add(&self, video: &[u8], preview: &str, people: Value) -> String {
        let init = self.init(0, true).await;
        self.put(&init["media"]["upload_url"], video.to_vec()).await;
        self.put(&init["thumb"]["upload_url"], preview.into()).await;
        let moment = json_of(self.commit(&init, people).await).await;
        self.state.storage.sync_album().await.unwrap();
        moment["id"].as_str().unwrap().to_string()
    }

    async fn read(&self, uri: &str, range: Option<&str>) -> (StatusCode, header::HeaderMap, Bytes) {
        let mut req = request("GET", uri, &self.cookie);
        if let Some(range) = range {
            req = req.header(header::RANGE, range);
        }
        let res = call(&self.app, req, Body::empty()).await;
        let (parts, body) = res.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        (parts.status, parts.headers, body)
    }

    async fn assert_shows(&self, moment: &str, video: &[u8], preview: &str) {
        let (status, headers, body) = self.read(&format!("/api/media/{moment}"), None).await;
        assert_eq!(
            (status, &headers[header::CONTENT_TYPE]),
            (StatusCode::OK, &"video/mp4".parse().unwrap())
        );
        assert!(body == video);
        let (_, headers, body) = self
            .read(&format!("/api/media/{moment}?variant=thumb"), None)
            .await;
        assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(body, preview);
    }

    /// Paths and content of all files that are not in the trash, shortcuts left out.
    fn files(&self) -> Vec<(String, Bytes)> {
        let drive = self.drive.lock();
        let mut files: Vec<_> = drive
            .nodes
            .iter()
            .filter(|(id, n)| !n.mime.contains("google-apps") && !drive.is_trashed(id))
            .map(|(id, n)| (drive.path(id), n.content.clone()))
            .collect();
        files.sort();
        files
    }

    fn assert_all_encrypted(&self) {
        for (path, content) in self.files() {
            assert!(path.ends_with(".age"), "{path}");
            assert!(content.starts_with(b"age-encryption.org/v1\n"), "{path}");
        }
    }

    async fn convert(&self) {
        self.change(json!({ "converting": true })).await;
        self.encryption().convert().await.unwrap();
    }
}

/// What the `age` tool does with the file and the key, without anything of the album.
#[allow(deprecated)]
fn age_opens(file: &[u8]) -> Vec<u8> {
    let key: age::x25519::Identity = TEST_KEY.parse().unwrap();
    let mut plain = Vec::new();
    age::Decryptor::new(file)
        .unwrap()
        .decrypt(std::iter::once(&key as _))
        .unwrap()
        .read_to_end(&mut plain)
        .unwrap();
    plain
}

/// What the page does with the key it gets (src/upload/encrypt.ts).
async fn page_encrypts(init: &Value, video: &[u8]) -> Vec<u8> {
    let bytes = |v: &Value| STANDARD.decode(v.as_str().unwrap()).unwrap();
    let encryption = &init["media"]["encryption"];
    let seal = Seal {
        header: bytes(&encryption["header"]),
        key: PayloadKey(bytes(&encryption["key"]).try_into().unwrap()),
    };
    let video = stream::iter([Ok::<_, std::io::Error>(Bytes::copy_from_slice(video))]);
    let parts: Vec<Bytes> = pieces::seal(&seal, video).try_collect().await.unwrap();
    parts.concat()
}

#[tokio::test]
async fn a_key_alone_changes_nothing() {
    let album = Album::new().await;
    let status = album.status().await;
    assert_eq!(
        (&status["available"], &status["enabled"]),
        (&json!(true), &json!(false))
    );
    let init = album.init(10, true).await;
    assert_eq!(init["media"]["encryption"], Value::Null);
    let moment = album
        .add(b"the video", "the preview", json!(["sora"]))
        .await;
    album
        .assert_shows(&moment, b"the video", "the preview")
        .await;
    let files = album.files();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|(path, _)| !path.ends_with(".age")));
    assert!(files.iter().any(|(_, content)| content == "the video"));
}

#[tokio::test]
async fn files_through_the_server_are_encrypted_and_play_from_anywhere() {
    let album = Album::encrypted().await;
    let video = content(3 * PIECE + 100);
    let moment = album.add(&video, "the preview", json!(["sora"])).await;
    album.assert_shows(&moment, &video, "the preview").await;
    album.assert_all_encrypted();
    let files = album.files();
    let stored = files
        .iter()
        .find(|(path, _)| path.starts_with("おもひでぽろぽろ/そら/") && path.ends_with(".mp4.age"));
    assert!(age_opens(&stored.unwrap().1) == video);

    let uri = format!("/api/media/{moment}");
    let size = video.len();
    for (range, from, to) in [
        ("bytes=0-1".to_string(), 0, 2),
        (
            format!("bytes={}-{}", PIECE - 1, PIECE),
            PIECE - 1,
            PIECE + 1,
        ),
        (format!("bytes={}-", 2 * PIECE + 7), 2 * PIECE + 7, size),
        ("bytes=-5".to_string(), size - 5, size),
    ] {
        let (status, headers, body) = album.read(&uri, Some(&range)).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            headers[header::CONTENT_RANGE],
            format!("bytes {from}-{}/{size}", to - 1)
        );
        assert_eq!(headers[header::CONTENT_LENGTH], (to - from).to_string());
        assert!(body == video[from..to], "{range}");
    }
    let (status, headers, _) = album.read(&uri, Some("bytes=999999999-")).await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(headers[header::CONTENT_RANGE], format!("bytes */{size}"));

    // Skipping ahead reads what is needed, not the whole video.
    album.drive.lock().downloaded = 0;
    album.read(&uri, Some("bytes=70000-70001")).await;
    assert_eq!(album.drive.lock().downloaded, PIECE + 16);

    // Saved under the name of the video.
    let (_, headers, _) = album.read(&format!("{uri}?download=1"), None).await;
    let name = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(name.ends_with(".mp4\""), "{name}");
}

#[tokio::test]
async fn a_page_encrypts_what_it_sends_to_drive() {
    let album = Album::encrypted().await;
    let video = content(2 * PIECE + 9);
    let init = album.init(video.len(), true).await;
    assert!(!init.to_string().contains("AGE-SECRET-KEY"));
    let file = page_encrypts(&init, &video).await;
    let url = &init["media"]["upload_url"];
    album.send(url, &file, 0, 100_000).await;
    let resume = format!(
        "/api/uploads/{}/resume",
        init["upload_id"].as_str().unwrap()
    );
    let rest = json_of(album.post(&resume, json!({})).await).await;
    assert_eq!(rest["received"], 100_000);
    album
        .send(&rest["upload_url"], &file, 100_000, file.len())
        .await;
    album
        .put(&init["thumb"]["upload_url"], b"preview".into())
        .await;

    let moment = json_of(album.commit(&init, json!(["sora"])).await).await;
    album
        .assert_shows(moment["id"].as_str().unwrap(), &video, "preview")
        .await;
    album.state.storage.sync_album().await.unwrap();
    album.assert_all_encrypted();

    // Drive's MD5 is that of the encrypted file, so the page tells its own.
    let picked = json!({ "files": [{ "size_bytes": video.len(), "media_type": "video" }] });
    let found = json_of(album.post("/api/uploads/duplicates", picked).await).await;
    assert_eq!(found["files"][0]["same_size"][0]["md5"], "the md5");
}

#[tokio::test]
async fn a_file_that_was_not_encrypted_as_told_is_not_posted() {
    let album = Album::encrypted().await;
    let video = content(PIECE + 1);
    let damages: [fn(&mut Vec<u8>); 4] = [
        |file| file.fill(0),
        // Made for another key, damaged at the start of the video, or at its end.
        |file| file[50] ^= 1,
        |file| *file.iter_mut().rev().nth(PIECE).unwrap() ^= 1,
        |file| *file.last_mut().unwrap() ^= 1,
    ];
    for damage in damages {
        let init = album.init(video.len(), true).await;
        let mut file = page_encrypts(&init, &video).await;
        damage(&mut file);
        let url = &init["media"]["upload_url"];
        assert_eq!(album.send(url, &file, 0, file.len()).await, 200);
        let refused = album.commit(&init, json!([])).await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_page_from_before_sends_through_the_server() {
    let album = Album::encrypted().await;
    let init = album.init(9, false).await;
    assert_eq!(init["media"]["mode"], "proxy");
    // And so does one that cannot reach Drive.
    let init = album.init(9, true).await;
    album
        .put(&init["media"]["fallback_url"], b"the video".into())
        .await;
    album
        .put(&init["thumb"]["upload_url"], b"preview".into())
        .await;
    let moment = json_of(album.commit(&init, json!([])).await).await;
    album
        .assert_shows(moment["id"].as_str().unwrap(), b"the video", "preview")
        .await;
    album.assert_all_encrypted();
}

#[tokio::test]
async fn only_owners_see_and_change_it() {
    let album = Album::new().await;
    let taro = session_cookie(&album.state, Some("taro"), "U2").await;
    for method in ["GET", "PATCH"] {
        let req = request(method, "/api/encryption", &taro);
        let res = call(&album.app, req, Body::from(r#"{"enabled":true}"#)).await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }
    assert_eq!(album.status().await["enabled"], false);

    // Without a key there is nothing to turn on.
    let state = test_state(&album.base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);
    let status = call(
        &app,
        request("GET", "/api/encryption", &cookie),
        Body::empty(),
    )
    .await;
    assert_eq!(json_of(status).await, json!({ "available": false }));
    let req = request("PATCH", "/api/encryption", &cookie);
    let res = call(&app, req, Body::from(r#"{"enabled":true}"#)).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn files_from_before_are_converted_and_back() {
    let album = Album::new().await;
    let long = content(2 * PIECE);
    let first = album.add(&long, "preview 1", json!(["sora", "taro"])).await;
    let second = album.add(b"short", "preview 2", json!(["hanako"])).await;
    let day = "2026-12-29".parse().unwrap();
    let store = album.state.storage.backup_store().unwrap();
    backup::run(&album.state.db, store, day).await.unwrap();
    let before = album.files();
    let tree = album.drive.lock().tree();
    assert_eq!(before.len(), 5);

    album.change(json!({ "enabled": true })).await;
    // Turning it on touches nothing by itself.
    album.encryption().convert().await.unwrap();
    assert_eq!(album.files(), before);
    let status = album.status().await;
    assert_eq!(
        (&status["left"], &status["encrypted"]),
        (&json!(2), &json!(0))
    );

    album.convert().await;
    album.assert_all_encrypted();
    let status = album.status().await;
    assert_eq!(
        (&status["left"], &status["encrypted"]),
        (&json!(0), &json!(2))
    );
    assert_eq!(status["converting"], false);
    album.assert_shows(&first, &long, "preview 1").await;
    album.assert_shows(&second, b"short", "preview 2").await;
    // Same folders, same names, and shortcuts that lead to the new files.
    let named = |tree: Vec<String>| -> Vec<String> {
        tree.iter().map(|path| path.replace(".age", "")).collect()
    };
    assert_eq!(named(album.drive.lock().tree()), tree);
    // The key alone opens everything, and it is what it was.
    for ((path, plain), (_, file)) in before.iter().zip(album.files()) {
        assert!(age_opens(&file) == *plain, "{path}");
    }
    // The originals can be got back from the trash.
    let trashed = |album: &Album| {
        let drive = album.drive.lock();
        drive.nodes.values().filter(|n| n.trashed).count()
    };
    assert!(trashed(&album) >= before.len());
    // The copy of the day is still known, so there is no second one.
    let again = backup::run(&album.state.db, store, day).await.unwrap();
    assert!(matches!(again, backup::Outcome::AlreadyStored { .. }));

    album.change(json!({ "enabled": false })).await;
    album.convert().await;
    let status = album.status().await;
    assert_eq!(
        (&status["left"], &status["encrypted"]),
        (&json!(0), &json!(0))
    );
    album.assert_shows(&first, &long, "preview 1").await;
    album.assert_shows(&second, b"short", "preview 2").await;
    // Old backups stay encrypted.
    let photos = |files: Vec<(String, Bytes)>| -> Vec<(String, Bytes)> {
        let kept = files
            .into_iter()
            .filter(|(path, _)| !path.starts_with(BACKUPS));
        kept.collect()
    };
    assert_eq!(photos(album.files()), photos(before));
}

#[tokio::test]
async fn converting_loses_nothing_when_something_goes_wrong() {
    let album = Album::new().await;
    let first = album.add(b"video 1", "preview 1", json!(["sora"])).await;
    let second = album.add(b"video 2", "preview 2", json!(["sora"])).await;
    let before = album.files();
    album.change(json!({ "enabled": true })).await;

    // Copies arrive damaged.
    album.drive.lock().spoil_uploads = true;
    album.change(json!({ "converting": true })).await;
    assert!(album.encryption().convert().await.is_err());
    assert_eq!(album.files(), before);
    assert_eq!(album.status().await["trouble"], "drive");
    album.drive.lock().spoil_uploads = false;

    // Too little space for the family's next photos.
    album.drive.lock().space = Some((10_000_000_000, 6_000_000_000));
    album.encryption().convert().await.unwrap();
    assert_eq!(album.files(), before);
    let status = album.status().await;
    assert_eq!(
        (&status["trouble"], &status["converting"]),
        (&json!("space"), &json!(true))
    );
    album.drive.lock().space = None;

    // The server was turned off with a finished copy that nothing pointed to yet.
    let copy = {
        let mut drive = album.drive.lock();
        let folder = drive
            .nodes
            .values()
            .find(|n| n.name.ends_with(".mp4"))
            .unwrap()
            .parent
            .clone();
        drive.add("copy.age", "application/octet-stream", &folder)
    };
    let original: String = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = ?")
        .bind(&first)
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO drive_conversions (old_id, new_id) VALUES (?, ?)")
        .bind(original)
        .bind(&copy)
        .execute(&album.state.db)
        .await
        .unwrap();
    album.encryption().convert().await.unwrap();
    assert!(!album.drive.lock().nodes.contains_key(&copy));
    album.assert_all_encrypted();
    assert_eq!(album.files().len(), before.len());
    album.assert_shows(&first, b"video 1", "preview 1").await;
    album.assert_shows(&second, b"video 2", "preview 2").await;
}

#[tokio::test]
async fn an_owner_can_stop_converting() {
    let album = Album::new().await;
    album.add(b"video", "preview", json!([])).await;
    let before = album.files();
    album
        .change(json!({ "enabled": true, "converting": true }))
        .await;
    album.change(json!({ "converting": false })).await;
    album.encryption().convert().await.unwrap();
    assert_eq!(album.files(), before);
    // Changing the setting stops it too, so that it never runs the other way by surprise.
    album.change(json!({ "converting": true })).await;
    album.change(json!({ "enabled": false })).await;
    assert_eq!(album.status().await["converting"], false);
}

#[tokio::test]
async fn a_deleted_photo_takes_its_key_along() {
    let album = Album::encrypted().await;
    let moment = album.add(b"video", "preview", json!([])).await;
    let req = request("DELETE", &format!("/api/moments/{moment}"), &album.cookie);
    json_of(call(&album.app, req, Body::empty()).await).await;
    album.state.storage.sync_album().await.unwrap();
    assert_eq!(album.files(), []);
    let keys: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM drive_encrypted_files")
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    assert_eq!(keys, 0);
}

#[tokio::test]
async fn the_server_does_not_start_without_the_right_key() {
    let album = Album::encrypted().await;
    let start = async |key: Option<&str>| {
        let server = server(&album.base, &album.state, &album.state.db, key);
        server.check_keys().await.map(|()| server)
    };
    let recipient = async || -> String {
        sqlx::query_scalar("SELECT recipient FROM drive_encryption")
            .fetch_one(&album.state.db)
            .await
            .unwrap()
    };
    let first = recipient().await;
    let other = new_key();
    // Also before the first file: the key may be in use for backups already.
    assert!(start(None).await.is_err());
    let moment = album.add(b"video", "preview", json!([])).await;

    let missing = start(None).await.err().unwrap().to_string();
    assert!(
        missing.contains("is not set") && missing.contains(&first),
        "{missing}"
    );
    let wrong = start(Some(&other)).await.err().unwrap().to_string();
    assert!(
        wrong.contains("another key") && wrong.contains("2 files"),
        "{wrong}"
    );
    assert!(!wrong.contains(&other));
    assert_eq!(recipient().await, first);
    assert!(start(Some(TEST_KEY)).await.is_ok());

    // A new key on top, the old one below: new files get the new one, old files still open.
    let both = format!("{other}\n{TEST_KEY}");
    let mut state = album.state.clone();
    state.storage = Arc::new(start(Some(&both)).await.unwrap());
    let album = Album {
        app: build_router(state.clone()),
        state,
        ..album
    };
    assert_ne!(recipient().await, first);
    album.assert_shows(&moment, b"video", "preview").await;
    let later = album.add(b"later", "preview", json!([])).await;
    album.assert_shows(&later, b"later", "preview").await;
    // The old key is needed until the old files are converted, too.
    let only_new = server(&album.base, &album.state, &album.state.db, Some(&other));
    assert!(only_new.check_keys().await.is_err());
    assert_eq!(album.status().await["left"], 1);
    album.convert().await;
    assert!(only_new.check_keys().await.is_ok());
    album.assert_shows(&moment, b"video", "preview").await;
}

#[tokio::test]
async fn with_everything_plain_again_the_key_can_go() {
    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    let no_key = server(&album.base, &album.state, &album.state.db, None);
    album.change(json!({ "enabled": false })).await;
    assert!(no_key.check_keys().await.is_err());
    album.convert().await;
    assert!(no_key.check_keys().await.is_ok());
}

#[tokio::test]
async fn the_nightly_copy_is_encrypted_and_restores_with_the_key() {
    let album = Album::encrypted().await;
    let moment = album.add(b"video", "preview", json!(["sora"])).await;
    let store = album.state.storage.backup_store().unwrap();
    let day = "2026-12-29".parse().unwrap();
    backup::run(&album.state.db, store, day).await.unwrap();
    album.assert_all_encrypted();
    let copy = {
        let drive = album.drive.lock();
        let id = drive.id_at(&format!("{BACKUPS}/omohide-2026-12-29.db.age"));
        drive.nodes[&id].content.clone()
    };
    // Nothing in the copy opens the files.
    let copy = age_opens(&copy);
    assert!(copy.starts_with(b"SQLite format 3"));
    assert!(!copy.windows(14).any(|w| w == b"AGE-SECRET-KEY"));

    let file = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    std::fs::write(&file, copy).unwrap();
    let db = crate::db::init_pool(
        &format!("sqlite://{}", file.display()),
        album.state.config.family_members.as_deref(),
    )
    .await
    .unwrap();
    let mut state = album.state.clone();
    let storage = server(&album.base, &state, &db, Some(TEST_KEY));
    storage.check_keys().await.unwrap();
    (state.storage, state.db) = (Arc::new(storage), db);
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let restored = Album {
        app: build_router(state.clone()),
        state,
        cookie,
        ..album
    };
    restored.assert_shows(&moment, b"video", "preview").await;
}

#[tokio::test]
async fn a_share_link_plays_an_encrypted_video_without_its_position() {
    let album = Album::encrypted().await;
    let film = crate::without_metadata::video::sample::film();
    let moment = album.add(&film, "preview", json!(["sora"])).await;
    let share = json!({ "scope": "moment", "target_ids": [moment] });
    let link = json_of(album.post("/api/shares", share).await).await;
    let uri = format!("/api/s/{}", link["token"].as_str().unwrap());
    let visitor = Album {
        cookie: session_cookie(&album.state, Some("taro"), "U-visitor").await,
        ..album
    };
    let req = request("GET", &uri, &visitor.cookie);
    let shared = json_of(call(&visitor.app, req, Body::empty()).await).await;
    let url = shared["moments"][0]["media_url"].as_str().unwrap();
    let url = url.replace("https://album.test", "");
    let (status, _, whole) = visitor.read(&url, None).await;
    assert_eq!((status, whole.len()), (StatusCode::OK, film.len()));
    let text = String::from_utf8_lossy(&whole);
    assert!(text.contains("PICTURE1") && !text.contains("SECRET"));
    let (_, _, part) = visitor.read(&url, Some("bytes=30-59")).await;
    assert_eq!(part, whole[30..60]);
}
