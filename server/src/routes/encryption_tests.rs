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

pub(super) struct Album {
    pub base: String,
    pub drive: Drive,
    pub state: AppState,
    pub app: Router,
    pub cookie: String,
}

/// Starts the server with this key and database.
async fn start(
    base: &str,
    state: &AppState,
    db: &SqlitePool,
    key: Option<&str>,
) -> anyhow::Result<GDriveStorage> {
    let mut cfg = state.config.gdrive.clone().unwrap();
    cfg.encryption_keys = key.map(|k| Arc::new(Keyring::parse(k).unwrap()));
    let server = GDriveStorage::new(cfg, state.http.clone(), db.clone()).with_base_url(base);
    server.check_keys().await?;
    Ok(server)
}

impl Album {
    pub async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let mut state = test_state(&base, None).await;
        let server = start(&base, &state, &state.db, Some(TEST_KEY)).await;
        state.storage = Arc::new(server.unwrap());
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        Album {
            app: build_router(state.clone()),
            base,
            drive,
            state,
            cookie,
        }
    }

    pub async fn encrypted() -> Self {
        let album = Album::new().await;
        album.change(json!({ "enabled": true })).await;
        album
    }

    /// The same album after a restart with this key.
    pub async fn restarted(self, key: Option<&str>) -> anyhow::Result<Self> {
        let mut state = self.state.clone();
        state.storage = Arc::new(start(&self.base, &state, &state.db, key).await?);
        Ok(Album {
            app: build_router(state.clone()),
            state,
            ..self
        })
    }

    pub async fn starts_with(&self, key: Option<&str>) -> Result<(), String> {
        let started = start(&self.base, &self.state, &self.state.db, key).await;
        started.map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn encryption(&self) -> &dyn FileEncryption {
        self.state.storage.encryption().unwrap()
    }

    pub async fn change(&self, change: Value) -> Value {
        let req = request("PATCH", "/api/encryption", &self.cookie);
        json_of(call(&self.app, req, change.to_string().into()).await).await
    }

    pub async fn status(&self) -> Value {
        let req = request("GET", "/api/encryption", &self.cookie);
        json_of(call(&self.app, req, Body::empty()).await).await
    }

    pub async fn post(&self, uri: &str, body: Value) -> axum::response::Response {
        let req = request("POST", uri, &self.cookie);
        call(&self.app, req, body.to_string().into()).await
    }

    pub async fn init(&self, size: usize, can_encrypt: bool) -> Value {
        let init = json!({
            "mime_type": "video/mp4", "media_type": "video", "size_bytes": size,
            "thumb_mime_type": "image/jpeg", "can_encrypt": can_encrypt,
        });
        json_of(self.post("/api/uploads/init", init).await).await
    }

    pub async fn put(&self, url: &Value, data: Vec<u8>) {
        let put = request("PUT", url.as_str().unwrap(), &self.cookie)
            .header(header::CONTENT_LENGTH, data.len());
        json_of(call(&self.app, put, data.into()).await).await;
    }

    /// Part of a file, sent from the page to Drive.
    pub async fn send(&self, url: &Value, file: &[u8], from: usize, to: usize) -> u16 {
        let range = format!("bytes {from}-{}/{}", to - 1, file.len());
        let put = self.state.http.put(url.as_str().unwrap());
        let put = put
            .header(header::ORIGIN, "https://album.test")
            .header(header::CONTENT_RANGE, range);
        let sent = put.body(file[from..to].to_vec()).send().await.unwrap();
        sent.status().as_u16()
    }

    pub async fn commit(&self, init: &Value, people: Value) -> axum::response::Response {
        self.commit_with(init, people, json!("the md5")).await
    }

    pub async fn commit_with(
        &self,
        init: &Value,
        people: Value,
        md5: Value,
    ) -> axum::response::Response {
        let commit = json!({
            "upload_id": init["upload_id"], "people": people, "caption": "",
            "notify_subscribers": false, "md5": md5,
        });
        self.post("/api/moments", commit).await
    }

    /// Posts a video with a preview through the server.
    pub async fn add(&self, video: &[u8], preview: &str, people: Value) -> String {
        let init = self.init(0, true).await;
        self.put(&init["media"]["upload_url"], video.to_vec()).await;
        self.put(&init["thumb"]["upload_url"], preview.into()).await;
        let moment = json_of(self.commit_with(&init, people, Value::Null).await).await;
        self.state.storage.sync_album().await.unwrap();
        moment["id"].as_str().unwrap().to_string()
    }

    pub async fn read(
        &self,
        uri: &str,
        range: Option<&str>,
    ) -> (StatusCode, header::HeaderMap, Bytes) {
        let mut req = request("GET", uri, &self.cookie);
        if let Some(range) = range {
            req = req.header(header::RANGE, range);
        }
        let res = call(&self.app, req, Body::empty()).await;
        let (parts, body) = res.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        (parts.status, parts.headers, body)
    }

    pub async fn assert_shows(&self, moment: &str, video: &[u8], preview: &str) {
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

    /// Paths and content of all files that are not in the trash, without shortcuts and the
    /// album's keys.
    pub fn files(&self) -> Vec<(String, Bytes)> {
        let drive = self.drive.lock();
        let mut files: Vec<_> = drive
            .nodes
            .iter()
            .filter(|(id, n)| !n.mime.contains("google-apps") && !drive.is_trashed(id))
            .filter(|(_, n)| n.name != "album-keys.age")
            .map(|(id, n)| (drive.path(id), n.content.clone()))
            .collect();
        files.sort();
        files
    }

    pub fn assert_all_encrypted(&self) {
        for (path, content) in self.files() {
            assert!(path.ends_with(".age"), "{path}");
            assert!(content.starts_with(b"age-encryption.org/v1\n"), "{path}");
        }
    }

    /// What runs in the background.
    pub async fn settle(&self) {
        self.encryption().convert().await.unwrap();
    }

    /// The files with the album's keys, also those in the trash.
    pub fn key_files(&self) -> Vec<Bytes> {
        let drive = self.drive.lock();
        let files = drive.nodes.values().filter(|n| n.name == "album-keys.age");
        files.map(|n| n.content.clone()).collect()
    }

    /// What someone gets who has nothing but Drive, the owner's key and the `age` tool.
    pub fn age_opens(&self, owner_key: &str, file: &[u8]) -> Option<Vec<u8>> {
        let mut keys = owner_key.to_string();
        for file in self.key_files() {
            if let Some(more) = age(owner_key, &file) {
                keys.push('\n');
                keys.push_str(&String::from_utf8(more).unwrap());
            }
        }
        age(&keys, file)
    }
}

/// `age -d -i keys file`
#[allow(deprecated)]
fn age(keys: &str, file: &[u8]) -> Option<Vec<u8>> {
    let keys: Vec<age::x25519::Identity> = keys
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.parse().unwrap())
        .collect();
    let mut plain = Vec::new();
    age::Decryptor::new(file)
        .unwrap()
        .decrypt(keys.iter().map(|k| k as &dyn age::Identity))
        .ok()?
        .read_to_end(&mut plain)
        .unwrap();
    Some(plain)
}

/// What the page does with the key it gets (src/upload/encrypt.ts).
pub(super) async fn page_encrypts(init: &Value, video: &[u8]) -> Vec<u8> {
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
    album.settle().await;
    assert_eq!(album.files(), files);
    assert!(album.key_files().is_empty());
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
    assert!(album.age_opens(TEST_KEY, &stored.unwrap().1).unwrap() == video);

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

    // Turning it on is all an owner does.
    let status = album.change(json!({ "enabled": true })).await;
    assert_eq!(
        (&status["left"], &status["encrypted"], &status["converting"]),
        (&json!(2), &json!(0), &json!(true))
    );
    album.settle().await;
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
    let mut now = named(album.drive.lock().tree());
    now.retain(|path| !path.ends_with("album-keys"));
    assert_eq!(now, tree);
    // The key alone opens everything, and it is what it was.
    for ((path, plain), (_, file)) in before.iter().zip(album.files()) {
        assert!(
            album.age_opens(TEST_KEY, &file).unwrap() == *plain,
            "{path}"
        );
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

    // Turning it off leaves everything as it is until an owner asks for more.
    let encrypted = album.files();
    album.change(json!({ "enabled": false })).await;
    album.settle().await;
    assert_eq!(album.files(), encrypted);
    album.change(json!({ "converting": true })).await;
    album.settle().await;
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
async fn the_copy_of_a_photo_for_the_screen_is_encrypted_like_the_photo() {
    let album = Album::new().await;
    let copy = |name: &str| [b"\xFF\xD8\xFF", name.as_bytes()].concat();
    let mut photos = Vec::new();
    for encrypt in [false, true] {
        album.change(json!({ "enabled": encrypt })).await;
        let id = album.add(b"the original", "preview", json!([])).await;
        sqlx::query("UPDATE moments SET media_type = 'photo'")
            .execute(&album.state.db)
            .await
            .unwrap();
        let url = json!(format!("/api/moments/{id}/screen"));
        album.put(&url, copy(&id)).await;
        photos.push(id);
    }
    album.settle().await;

    album.assert_all_encrypted();
    assert_eq!(album.files().len(), 6);
    for id in photos {
        let (_, headers, body) = album
            .read(&format!("/api/media/{id}?variant=screen"), None)
            .await;
        assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(body, copy(&id));
    }
}

#[tokio::test]
async fn turning_it_off_stops_converting() {
    let album = Album::new().await;
    album.add(b"video", "preview", json!([])).await;
    let before = album.files();
    album.change(json!({ "enabled": true })).await;
    album.change(json!({ "enabled": false })).await;
    album.settle().await;
    assert_eq!(album.files(), before);
    assert_eq!(album.status().await["converting"], false);
    // Getting the files back as they were can be stopped too.
    album.change(json!({ "enabled": true })).await;
    album.settle().await;
    let encrypted = album.files();
    album
        .change(json!({ "enabled": false, "converting": true }))
        .await;
    album.change(json!({ "converting": false })).await;
    album.settle().await;
    assert_eq!(album.files(), encrypted);
}

#[tokio::test]
async fn what_was_left_as_it_is_gets_encrypted_without_being_asked() {
    let album = Album::new().await;
    // The page was opened before encryption was turned on, and sends when everything is done.
    let init = album.init(9, true).await;
    album.change(json!({ "enabled": true })).await;
    album.settle().await;
    assert_eq!(album.status().await["converting"], false);
    let url = &init["media"]["upload_url"];
    assert_eq!(album.send(url, b"the video", 0, 9).await, 200);
    album
        .put(&init["thumb"]["upload_url"], b"preview".into())
        .await;
    let moment = json_of(album.commit(&init, json!([])).await).await;
    assert!(
        album
            .files()
            .iter()
            .any(|(_, content)| content == "the video")
    );
    let status = album.status().await;
    assert_eq!(
        (&status["left"], &status["converting"]),
        (&json!(1), &json!(true))
    );
    album.settle().await;
    album.assert_all_encrypted();
    album
        .assert_shows(moment["id"].as_str().unwrap(), b"the video", "preview")
        .await;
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
    let owner = Keyring::parse(TEST_KEY).unwrap().current().to_string();
    let other = new_key();
    // Also before the first file: the key may be in use for backups already.
    assert!(album.starts_with(None).await.is_err());
    album.add(b"video", "preview", json!([])).await;

    let missing = album.starts_with(None).await.unwrap_err();
    assert!(
        missing.contains("is not set") && missing.contains(&owner),
        "{missing}"
    );
    let wrong = album.starts_with(Some(&other)).await.unwrap_err();
    assert!(
        wrong.contains("another key") && wrong.contains("2 files") && wrong.contains(&owner),
        "{wrong}"
    );
    assert!(!wrong.contains(&other));
    // Drive is asked too, and the server says so when it could not be.
    album.drive.lock().token_revoked = true;
    let unsure = album.starts_with(Some(&other)).await.unwrap_err();
    assert!(unsure.contains("could not be asked"), "{unsure}");
    // With the right key it needs nothing from Drive to start.
    assert_eq!(album.starts_with(Some(TEST_KEY)).await, Ok(()));
}

#[tokio::test]
async fn a_new_key_touches_no_photo_and_the_old_one_opens_nothing_any_more() {
    let album = Album::encrypted().await;
    let video = content(PIECE + 5);
    let moment = album.add(&video, "preview", json!(["sora"])).await;
    let store = album.state.storage.backup_store().unwrap();
    let day = "2026-12-29".parse().unwrap();
    backup::run(&album.state.db, store, day).await.unwrap();
    album.settle().await;
    let before = album.files();
    let old_keys = album.key_files();
    assert_eq!(old_keys.len(), 1);
    assert!(
        before
            .iter()
            .all(|(_, f)| album.age_opens(TEST_KEY, f).is_some())
    );
    assert_eq!(album.status().await["key_change"], Value::Null);

    // The new one in front of the old one, in the same line.
    let new = new_key();
    let album = album
        .restarted(Some(&format!("{new} {TEST_KEY}")))
        .await
        .unwrap();
    // It is not done yet, and nobody notices.
    assert_eq!(album.status().await["key_change"], "running");
    album.assert_shows(&moment, &video, "preview").await;
    album.drive.lock().calls.clear();
    album.drive.lock().downloaded = 0;
    album.settle().await;
    let status = album.status().await;
    assert_eq!(status["key_change"], "done");
    assert_eq!(status["key"], Keyring::parse(&new).unwrap().current());
    assert_eq!(status["left"], 0);

    // One small file changed, however large the album is.
    assert_eq!(album.files(), before);
    assert!(album.drive.lock().downloaded < 5_000);
    let new_keys = album.key_files();
    assert_eq!(new_keys.len(), 1);
    for (path, file) in &before {
        assert!(album.age_opens(TEST_KEY, file).is_none(), "{path}");
        assert!(album.age_opens(&new, file).is_some(), "{path}");
    }

    // The old one can go. New files get a key that the old one never opened.
    let album = album.restarted(Some(&new)).await.unwrap();
    assert!(album.starts_with(Some(TEST_KEY)).await.is_err());
    album.settle().await;
    assert_eq!(album.key_files(), new_keys);
    assert_eq!(album.status().await["key_change"], Value::Null);
    album.assert_shows(&moment, &video, "preview").await;
    let later = album.add(b"later", "preview", json!(["taro"])).await;
    album.assert_shows(&later, b"later", "preview").await;
    let stolen = String::from_utf8(age(TEST_KEY, &old_keys[0]).unwrap()).unwrap();
    for (path, file) in album.files() {
        let known = before.iter().any(|(p, _)| *p == path);
        assert_eq!(age(&stolen, &file).is_some(), known, "{path}");
    }
}

#[tokio::test]
async fn a_change_of_the_key_survives_trouble_with_drive() {
    let album = Album::encrypted().await;
    let moment = album.add(b"video", "preview", json!([])).await;
    let new = new_key();
    let both = format!("{new}\n{TEST_KEY}");
    let album = album.restarted(Some(&both)).await.unwrap();

    // The file with the keys arrives damaged: the old one stays, and stays in use.
    album.drive.lock().spoil_uploads = true;
    assert!(album.encryption().convert().await.is_err());
    album.drive.lock().spoil_uploads = false;
    assert_eq!(album.status().await["key_change"], "running");
    assert_eq!(album.key_files().len(), 1);
    assert!(age(TEST_KEY, &album.key_files()[0]).is_some());
    album.assert_shows(&moment, b"video", "preview").await;
    let meanwhile = album.add(b"meanwhile", "preview", json!([])).await;

    // It arrives, but the old one could not be deleted. A restart puts that right.
    let old = {
        let mut drive = album.drive.lock();
        let ids = drive
            .nodes
            .iter()
            .filter(|(_, n)| n.name == "album-keys.age")
            .map(|(id, _)| id.clone());
        let ids: Vec<_> = ids.collect();
        drive.broken = ids.clone();
        ids
    };
    assert_eq!(old.len(), 1);
    assert!(album.encryption().convert().await.is_err());
    assert_eq!(album.key_files().len(), 2);
    // Not "done": the old key still opens something.
    assert_eq!(album.status().await["key_change"], Value::Null);
    album.drive.lock().broken.clear();
    let album = album.restarted(Some(&both)).await.unwrap();
    album.settle().await;
    assert_eq!(album.key_files().len(), 1);
    assert!(age(TEST_KEY, &album.key_files()[0]).is_none());

    let album = album.restarted(Some(&new)).await.unwrap();
    album.assert_shows(&moment, b"video", "preview").await;
    album
        .assert_shows(&meanwhile, b"meanwhile", "preview")
        .await;
}

#[tokio::test]
async fn keys_that_disappear_from_drive_are_put_back_every_night() {
    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    album.settle().await;
    let keys = album.key_files();
    {
        let mut drive = album.drive.lock();
        let mut all = drive.nodes.values_mut();
        all.find(|n| n.name == "album-keys.age").unwrap().trashed = true;
    }
    let store = album.state.storage.backup_store().unwrap();
    let day = "2026-12-29".parse().unwrap();
    backup::run(&album.state.db, store, day).await.unwrap();
    let opened = |files: &[Bytes]| -> Vec<_> { files.iter().map(|f| age(TEST_KEY, f)).collect() };
    let now = album.key_files();
    assert_eq!(now.len(), 2);
    assert_eq!(opened(&now)[1], opened(&keys)[0]);
}

/// As it was before the album had keys of its own.
#[tokio::test]
async fn files_that_the_owners_key_opens_directly_survive_its_change() {
    let album = Album::encrypted().await;
    let moment = album.add(b"video", "preview", json!([])).await;
    let owner = Keyring::parse(TEST_KEY).unwrap();
    let video = stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(b"video"))]);
    let seal = owner.seal().unwrap();
    let file: Vec<Bytes> = pieces::seal(&seal, video).try_collect().await.unwrap();
    let id: String = sqlx::query_scalar("SELECT object_key FROM moments")
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    album
        .drive
        .lock()
        .nodes
        .retain(|_, n| n.name != "album-keys.age");
    album.drive.lock().nodes.get_mut(&id).unwrap().content = file.concat().into();
    let thumb: String = sqlx::query_scalar("SELECT thumb_object_key FROM moments")
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    for (sql, value) in [
        (
            "DELETE FROM drive_album_keys WHERE ?1 = ?1",
            owner.current(),
        ),
        (
            "UPDATE drive_encryption SET recipient = ?1",
            owner.current(),
        ),
        (
            "DELETE FROM drive_encrypted_files WHERE drive_id = ?1",
            &thumb,
        ),
        (
            "UPDATE drive_encrypted_files SET recipient = ?1",
            owner.current(),
        ),
        (
            "UPDATE moments SET thumb_object_key = NULL WHERE ?1 = ?1",
            "",
        ),
    ] {
        let query = sqlx::query(sql).bind(value);
        query.execute(&album.state.db).await.unwrap();
    }
    sqlx::query("UPDATE drive_encrypted_files SET header = ?")
        .bind(&seal.header)
        .execute(&album.state.db)
        .await
        .unwrap();

    let shows = async |album: &Album| {
        let (status, _, body) = album.read(&format!("/api/media/{moment}"), None).await;
        assert_eq!((status, &body[..]), (StatusCode::OK, &b"video"[..]));
    };
    let album = album.restarted(Some(TEST_KEY)).await.unwrap();
    shows(&album).await;
    let new = new_key();
    let album = album
        .restarted(Some(&format!("{new} {TEST_KEY}")))
        .await
        .unwrap();
    album.settle().await;
    let album = album.restarted(Some(&new)).await.unwrap();
    shows(&album).await;
    assert_eq!(album.status().await["left"], 0);
    let stored = album.drive.lock().nodes[&id].content.clone();
    assert_eq!(stored, file.concat());
    assert_eq!(album.age_opens(&new, &stored).unwrap(), b"video");
}

#[tokio::test]
async fn with_everything_plain_again_the_key_can_go() {
    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    album.change(json!({ "enabled": false })).await;
    assert!(album.starts_with(None).await.is_err());
    album.change(json!({ "converting": true })).await;
    album.settle().await;
    assert_eq!(album.starts_with(None).await, Ok(()));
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
    let copy = album.age_opens(TEST_KEY, &copy).unwrap();
    assert!(copy.starts_with(b"SQLite format 3"));
    assert!(!copy.windows(14).any(|w| w == b"AGE-SECRET-KEY"));

    // The owner's key was changed after that night, and the old one is gone.
    let new = new_key();
    let both = format!("{new} {TEST_KEY}");
    let album = album.restarted(Some(&both)).await.unwrap();
    album.settle().await;

    let file = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    std::fs::write(&file, copy).unwrap();
    let db = crate::db::init_pool(
        &format!("sqlite://{}", file.display()),
        album.state.config.family_members.as_deref(),
    )
    .await
    .unwrap();
    let mut state = album.state.clone();
    let storage = start(&album.base, &state, &db, Some(&new)).await.unwrap();
    (state.storage, state.db) = (Arc::new(storage), db);
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let restored = Album {
        app: build_router(state.clone()),
        state,
        cookie,
        ..album
    };
    restored.assert_shows(&moment, b"video", "preview").await;
    // Someone deletes the file with the keys just after the start. The server still has them.
    restored
        .drive
        .lock()
        .nodes
        .retain(|_, n| n.name != "album-keys.age");
    restored.settle().await;
    let restored = restored.restarted(Some(&new)).await.unwrap();
    restored.assert_shows(&moment, b"video", "preview").await;
    assert_eq!(restored.key_files().len(), 1);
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
