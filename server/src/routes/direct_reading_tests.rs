//! Family devices that load encrypted photos and videos from Google Drive themselves: who may, what
//! they get, and what the view-only account can see.

use std::{sync::Arc, time::Duration};

use axum::{Router, body::Body, http::StatusCode, http::header, response::Response};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{TryStreamExt, stream};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, start_fake_drive},
};
use crate::{
    backup,
    encryption::{
        Keyring, PayloadKey,
        pieces::{PIECE, Stretch},
        tests::{TEST_KEY, content},
    },
    state::AppState,
    storage::{
        gdrive::GDriveStorage,
        gdrive_viewer::{ViewerKey, tests::key_file},
    },
};

const VIEWER: &str = "viewer@album.test";

struct Album {
    app: Router,
    state: AppState,
    drive: Drive,
    owner: String,
    member: String,
}

impl Album {
    async fn with(viewer: bool) -> Self {
        let (base, drive) = start_fake_drive().await;
        let mut state = test_state(&base, None).await;
        let mut cfg = state.config.gdrive.clone().unwrap();
        cfg.encryption_keys = Some(Arc::new(Keyring::parse(TEST_KEY).unwrap()));
        cfg.viewer_key = viewer.then(|| ViewerKey::parse(&key_file()).unwrap());
        let storage =
            GDriveStorage::new(cfg, state.http.clone(), state.db.clone()).with_base_url(&base);
        storage.check_keys().await.unwrap();
        state.storage = Arc::new(storage);
        Self {
            owner: session_cookie(&state, Some("hanako"), "U1").await,
            member: session_cookie(&state, Some("taro"), "U2").await,
            app: build_router(state.clone()),
            state,
            drive,
        }
    }

    /// Encryption is on, and everyone's devices may.
    async fn new() -> Self {
        let album = Self::with(true).await;
        album.encrypt(true).await;
        album.allow("everyone").await;
        album
    }

    async fn send(&self, method: &str, uri: &str, body: impl Into<Body>, who: &str) -> Response {
        call(&self.app, request(method, uri, who), body.into()).await
    }

    async fn get(&self, uri: &str, who: &str) -> Value {
        json_of(self.send("GET", uri, Body::empty(), who).await).await
    }

    async fn encrypt(&self, enabled: bool) {
        let change = json!({ "enabled": enabled }).to_string();
        json_of(
            self.send("PATCH", "/api/encryption", change, &self.owner)
                .await,
        )
        .await;
        self.settle().await;
    }

    /// What runs in the background.
    async fn settle(&self) {
        let storage = &self.state.storage;
        storage.encryption().unwrap().convert().await.unwrap();
        storage.sync_album().await.unwrap();
    }

    async fn try_to_allow(&self, whom: &str) -> Response {
        let change = json!({ "allowed_for": whom }).to_string();
        self.send("PATCH", "/api/direct-reading", change, &self.owner)
            .await
    }

    async fn allow(&self, whom: &str) {
        json_of(self.try_to_allow(whom).await).await;
    }

    /// Posts a video with a preview, and returns its id.
    async fn post(&self, video: &[u8]) -> String {
        let init = json!({
            "mime_type": "video/mp4", "media_type": "video", "size_bytes": 0,
            "thumb_mime_type": "image/jpeg",
        });
        let init = self.send("POST", "/api/uploads/init", init.to_string(), &self.owner);
        let init = json_of(init.await).await;
        for (target, file) in [("media", video), ("thumb", b"the preview")] {
            let url = init[target]["upload_url"].as_str().unwrap();
            let put = request("PUT", url, &self.owner).header(header::CONTENT_LENGTH, file.len());
            json_of(call(&self.app, put, file.to_vec().into()).await).await;
        }
        let commit = json!({
            "upload_id": init["upload_id"], "people": ["taro"], "caption": "",
            "notify_subscribers": false, "has_thumb": true,
        });
        let moment = self.send("POST", "/api/moments", commit.to_string(), &self.owner);
        let moment = json_of(moment.await).await;
        self.state.storage.sync_album().await.unwrap();
        moment["id"].as_str().unwrap().to_string()
    }

    async fn ask(&self, id: &str, who: &str) -> Value {
        self.get(&format!("/api/media/{id}/direct"), who).await
    }

    /// Asks until the file is shared with the view-only account.
    async fn open(&self, id: &str) -> Value {
        for _ in 0..200 {
            let answer = self.ask(id, &self.member).await;
            if !answer["file"].is_null() {
                return answer;
            }
            assert_eq!(answer["again_in"], 3, "it will not come");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the file was never shared");
    }

    /// What a device gets from Drive with what it was given.
    async fn load(&self, file: &Value, range: &str) -> (u16, Vec<u8>) {
        let res = self
            .state
            .http
            .get(file["url"].as_str().unwrap())
            .bearer_auth(file["token"].as_str().unwrap())
            .header(header::RANGE, range)
            .send()
            .await
            .unwrap();
        (res.status().as_u16(), res.bytes().await.unwrap().to_vec())
    }

    /// Paths of everything that the view-only account can open.
    fn in_sight(&self) -> Vec<String> {
        let drive = self.drive.lock();
        let seen = drive.nodes.keys().filter(|id| drive.can_see(VIEWER, id));
        seen.map(|id| drive.path(id)).collect()
    }
}

#[tokio::test]
async fn a_device_loads_and_opens_the_file_itself() {
    let album = Album::new().await;
    let video = content(3 * PIECE + 100);
    let id = album.post(&video).await;

    let answer = album.open(&id).await;
    assert!(answer["name"].as_str().unwrap().ends_with(".mp4"));
    let file = &answer["file"];
    assert_eq!(file["mime_type"], "video/mp4");
    assert_eq!(file["size"], video.len());
    assert!(file["expires_in"].as_i64().unwrap() > 600);

    // From the middle on, as src/direct/ does it.
    let from = PIECE + 7;
    let stretch = Stretch::new(from as u64..video.len() as u64, video.len() as u64);
    let sealed = stretch.sealed();
    let start = file["start"].as_u64().unwrap();
    let range = format!("bytes={}-{}", start + sealed.start, start + sealed.end - 1);
    let (status, stored) = album.load(file, &range).await;
    assert_eq!(status, 206);
    let key = STANDARD.decode(file["key"].as_str().unwrap()).unwrap();
    let stored = stream::iter([Ok::<_, std::io::Error>(stored.into())]);
    let opened: Vec<_> = stretch
        .open(&PayloadKey(key.try_into().unwrap()), stored)
        .try_collect()
        .await
        .unwrap();
    assert!(opened.concat() == video[from..]);
}

#[tokio::test]
async fn the_view_only_account_sees_nothing_but_encrypted_photos_and_videos() {
    let album = Album::new().await;
    let looked_at = album.post(b"video 1").await;
    album.post(b"video 2").await;
    let store = album.state.storage.backup_store().unwrap();
    let today = backup::backup_day(chrono::Utc::now());
    backup::run(&album.state.db, store, today).await.unwrap();
    album.open(&looked_at).await;

    // One file. Not the folders, the preview, the other video, the album's keys or the database.
    let seen = album.in_sight();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].starts_with("おもひでぽろぽろ/たろう/") && seen[0].ends_with(".mp4.age"));
    let drive = album.drive.lock();
    let app_files = drive
        .nodes
        .keys()
        .filter(|id| drive.path(id).contains("アプリ用データ"));
    assert!(app_files.clone().count() > 4);
    assert!(app_files.clone().all(|id| !drive.can_see(VIEWER, id)));
}

#[tokio::test]
async fn the_file_is_shared_once() {
    let album = Album::new().await;
    let id = album.post(b"video").await;
    album.open(&id).await;
    album.open(&id).await;
    let drive = album.drive.lock();
    let shares = drive.calls.iter().filter(|c| c.starts_with("SHARE"));
    assert_eq!(shares.count(), 1);
}

#[tokio::test]
async fn nothing_is_handed_out_while_a_file_is_not_encrypted() {
    let album = Album::with(true).await;
    let id = album.post(b"from before").await;
    album.allow("everyone").await;
    let no = json!({ "file": null, "again_in": 300 });
    assert_eq!(album.ask(&id, &album.member).await, no);
    let setting = album.get("/api/direct-reading", &album.owner).await;
    assert_eq!(setting["ready"], false);

    // On, but the file from before still waits.
    let change = json!({ "enabled": true }).to_string();
    album
        .send("PATCH", "/api/encryption", change, &album.owner)
        .await;
    assert_eq!(album.ask(&id, &album.member).await, no);
    album.settle().await;
    let setting = album.get("/api/direct-reading", &album.owner).await;
    assert_eq!(setting["ready"], true);
    album.open(&id).await;
    // The original in Drive's trash was never shared.
    assert_eq!(album.in_sight().len(), 1);

    // One that is not encrypted turns up.
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend,
            object_key, mime_type, captured_at, created_at)
         VALUES ('m-plain', 'hanako', 'photo', '', '', 'gdrive', 'plain', 'image/jpeg', 1, 1)",
    )
    .execute(&album.state.db)
    .await
    .unwrap();
    assert_eq!(album.ask(&id, &album.member).await, no);
    sqlx::query("DELETE FROM moments WHERE id = 'm-plain'")
        .execute(&album.state.db)
        .await
        .unwrap();
    album.open(&id).await;

    let change = json!({ "enabled": false }).to_string();
    album
        .send("PATCH", "/api/encryption", change, &album.owner)
        .await;
    assert_eq!(album.ask(&id, &album.member).await, no);
}

#[tokio::test]
async fn only_whoever_may_see_the_photo_gets_its_key() {
    let album = Album::new().await;
    let id = album.post(b"video").await;
    album.open(&id).await;
    let uri = format!("/api/media/{id}/direct");

    let not_joined = session_cookie(&album.state, None, "U-new").await;
    for stranger in ["", &not_joined] {
        let refused = album.send("GET", &uri, Body::empty(), stranger).await;
        assert!(refused.status().is_client_error());
        assert!(!text_of(refused).await.contains("token"));
    }
    let answer = album.send("GET", &uri, Body::empty(), &album.member).await;
    assert_eq!(answer.headers()[header::CACHE_CONTROL], "no-store");

    let removed = album
        .send(
            "DELETE",
            "/api/family/people/taro",
            Body::empty(),
            &album.owner,
        )
        .await;
    assert_eq!(removed.status(), StatusCode::OK);
    let refused = album.send("GET", &uri, Body::empty(), &album.member).await;
    assert!(refused.status().is_client_error());

    // By post, never by a file's own id.
    let file: String = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = ?")
        .bind(&id)
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    let by_file = format!("/api/media/{file}/direct");
    let unknown = album
        .send("GET", &by_file, Body::empty(), &album.owner)
        .await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn owners_try_it_first_and_can_turn_it_off() {
    let album = Album::new().await;
    let id = album.post(b"video").await;
    album.open(&id).await;
    let is_on = async |who: &str| {
        let me = album.get("/api/auth/me", who).await["direct_reading"] == true;
        assert_eq!(me, !album.ask(&id, who).await["file"].is_null());
        me
    };
    for (allowed_for, owner, member) in [
        ("everyone", true, true),
        ("owners", true, false),
        ("off", false, false),
    ] {
        album.allow(allowed_for).await;
        assert_eq!(is_on(&album.owner).await, owner, "{allowed_for}");
        assert_eq!(is_on(&album.member).await, member, "{allowed_for}");
    }

    for method in ["GET", "PATCH"] {
        let change = json!({ "allowed_for": "everyone" }).to_string();
        let refused = album
            .send(method, "/api/direct-reading", change, &album.member)
            .await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn without_the_account_the_album_works_as_before() {
    let album = Album::with(false).await;
    album.encrypt(true).await;
    let id = album.post(b"video").await;
    let setting = album.get("/api/direct-reading", &album.owner).await;
    assert_eq!(setting, json!({ "available": false }));
    assert_eq!(
        album.try_to_allow("everyone").await.status(),
        StatusCode::BAD_REQUEST
    );
    assert!(album.ask(&id, &album.member).await["file"].is_null());
    let uri = format!("/api/media/{id}?direct=1");
    let video = album.send("GET", &uri, Body::empty(), &album.member).await;
    assert_eq!(text_of(video).await, "video");
}

#[tokio::test]
async fn turning_it_on_says_when_google_refuses() {
    let album = Album::with(true).await;
    album.encrypt(true).await;
    let id = album.post(b"video").await;
    album.drive.lock().too_many_shares = true;
    let refused = album.try_to_allow("everyone").await;
    assert_eq!(refused.status(), StatusCode::BAD_GATEWAY);
    let setting = album.get("/api/direct-reading", &album.owner).await;
    assert_eq!(setting["allowed_for"], "off");

    // Later: what cannot be shared goes on through the server, and Google is left alone.
    sqlx::query("UPDATE direct_reading SET allowed_for = 'everyone'")
        .execute(&album.state.db)
        .await
        .unwrap();
    album.drive.lock().too_many_shares = false;
    assert_eq!(album.ask(&id, &album.member).await["again_in"], 3);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(album.ask(&id, &album.member).await["file"].is_null());
    assert!(album.in_sight().is_empty());
}

#[tokio::test]
async fn a_file_is_shared_only_after_a_look_at_what_is_in_it() {
    let album = Album::new().await;
    let video = content(2 * PIECE + 9);
    let id = album.post(&video).await;
    let file: String = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = ?")
        .bind(&id)
        .fetch_one(&album.state.db)
        .await
        .unwrap();
    let stored = album.drive.lock().nodes[&file].content.to_vec();
    let start = stored.len() - video.len() - 3 * 16;

    let mut not_encrypted = stored.clone();
    not_encrypted[start..start + PIECE].copy_from_slice(&video[..PIECE]);
    let mut other_header = stored.clone();
    other_header[start - 1] ^= 1;
    for wrong in [
        video.clone(),
        not_encrypted,
        other_header,
        stored[..start].to_vec(),
    ] {
        album.drive.lock().nodes.get_mut(&file).unwrap().content = wrong.into();
        assert_eq!(album.ask(&id, &album.member).await["again_in"], 3);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(album.in_sight().is_empty());
    }

    album.drive.lock().nodes.get_mut(&file).unwrap().content = stored.into();
    album.open(&id).await;
}

#[tokio::test]
async fn a_deleted_file_is_no_longer_listed_as_shared() {
    let album = Album::new().await;
    let id = album.post(b"video").await;
    album.open(&id).await;
    let shared = async || -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM drive_viewable_files")
            .fetch_one(&album.state.db)
            .await
            .unwrap()
    };
    assert_eq!(shared().await, 1);
    let uri = format!("/api/moments/{id}");
    let deleted = album
        .send("DELETE", &uri, Body::empty(), &album.owner)
        .await;
    assert!(deleted.status().is_success());
    album.settle().await;
    assert_eq!(shared().await, 0);
}
