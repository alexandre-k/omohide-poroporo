//! What looking at photos and videos takes from Drive and sends out: nothing that the device has
//! already, and no more pixels than its screen can show.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderName, StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, start_fake_drive},
};
use crate::state::AppState;

/// A whole JPEG with nothing in it that has to be taken out.
const COPY: &[u8] = b"\xFF\xD8\xFF\xDA\0\x02small enough\xFF\xD9";
const ORIGINAL: &[u8] = b"\xFF\xD8\xFF\xDA\0\x02many more pixels\xFF\xD9";

struct Album {
    app: Router,
    state: AppState,
    drive: Drive,
    cookie: String,
}

impl Album {
    async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        Self {
            app: build_router(state.clone()),
            state,
            drive,
            cookie,
        }
    }

    async fn send(&self, method: &str, uri: &str, body: impl Into<Body>) -> Response {
        call(&self.app, request(method, uri, &self.cookie), body.into()).await
    }

    async fn post(&self, media_type: &str) -> String {
        let init = json!({ "mime_type": "image/jpeg", "media_type": media_type }).to_string();
        let init = json_of(self.send("POST", "/api/uploads/init", init).await).await;
        let url = init["media"]["upload_url"].as_str().unwrap();
        self.send("PUT", url, ORIGINAL).await;
        let commit = json!({
            "upload_id": init["upload_id"], "people": ["taro"], "caption": "",
            "notify_subscribers": false, "has_thumb": false,
        });
        let moment = self.send("POST", "/api/moments", commit.to_string()).await;
        json_of(moment).await["id"].as_str().unwrap().to_string()
    }

    async fn send_copy(&self, id: &str, body: impl Into<Body>) -> Response {
        self.send("PUT", &format!("/api/moments/{id}/screen"), body)
            .await
    }

    async fn get(&self, uri: &str, headers: &[(HeaderName, &str)]) -> Response {
        let mut req = request("GET", uri, &self.cookie);
        for (name, value) in headers {
            req = req.header(name, *value);
        }
        call(&self.app, req, Body::empty()).await
    }

    /// How often Drive was asked for a file since the last time.
    fn reads(&self) -> usize {
        std::mem::take(&mut self.drive.lock().reads)
    }

    fn copies_in_drive(&self) -> usize {
        let files = self.drive.lock().files();
        files.iter().filter(|f| f.contains("サムネイル")).count()
    }

    async fn share(&self, id: &str) -> Value {
        let body = json!({ "scope": "moment", "target_ids": [id] }).to_string();
        json_of(self.send("POST", "/api/shares", body).await).await
    }
}

fn tag(res: &Response) -> String {
    res.headers()[header::ETAG].to_str().unwrap().to_string()
}

async fn bytes_of(res: Response) -> Vec<u8> {
    to_bytes(res.into_body(), usize::MAX).await.unwrap().into()
}

#[tokio::test]
async fn what_the_device_has_is_not_sent_again() {
    let album = Album::new().await;
    let id = album.post("photo").await;
    let link = album.share(&id).await;
    let shared = format!("/api/media/{id}?share={}", link["token"].as_str().unwrap());

    for uri in [
        format!("/api/media/{id}"),
        format!("/api/media/{id}?download=1"),
        shared,
    ] {
        let first = album.get(&uri, &[]).await;
        assert_eq!(first.status(), StatusCode::OK, "{uri}");
        let tag = tag(&first);
        assert_eq!(bytes_of(first).await, ORIGINAL);
        album.reads();

        for known in [tag.clone(), format!("\"other\", W/{tag}")] {
            let again = album.get(&uri, &[(header::IF_NONE_MATCH, &known)]).await;
            assert_eq!(again.status(), StatusCode::NOT_MODIFIED, "{uri}");
            assert_eq!(again.headers()[header::ETAG], *tag);
            assert!(again.headers().contains_key(header::CACHE_CONTROL));
            assert_eq!(bytes_of(again).await, b"");
        }
        assert_eq!(album.reads(), 0, "{uri}");

        let other = album
            .get(&uri, &[(header::IF_NONE_MATCH, "\"other\"")])
            .await;
        assert_eq!(bytes_of(other).await, ORIGINAL);
    }
}

#[tokio::test]
async fn a_device_that_may_not_look_any_more_hears_so_even_with_the_file() {
    let album = Album::new().await;
    let id = album.post("photo").await;
    let link = album.share(&id).await;
    let token = link["token"].as_str().unwrap();
    let uri = format!("/api/media/{id}");
    let shared = format!("{uri}?share={token}");
    let tag_there = tag(&album.get(&uri, &[]).await);
    let tag_shared = tag(&album.get(&shared, &[]).await);

    album
        .send("DELETE", &format!("/api/shares/{token}"), Body::empty())
        .await;
    let ended = album
        .get(&shared, &[(header::IF_NONE_MATCH, &tag_shared)])
        .await;
    assert!(ended.status().is_client_error());

    album.send("POST", "/api/auth/logout", Body::empty()).await;
    let left = album
        .get(&uri, &[(header::IF_NONE_MATCH, &tag_there)])
        .await;
    assert_eq!(left.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_video_goes_on_from_the_middle_only_when_it_is_the_same() {
    let album = Album::new().await;
    let id = album.post("video").await;
    let uri = format!("/api/media/{id}");
    let part = (header::RANGE, "bytes=6-9");

    let plain = album.get(&uri, std::slice::from_ref(&part)).await;
    assert_eq!(plain.status(), StatusCode::PARTIAL_CONTENT);
    let tag = tag(&plain);
    assert_eq!(bytes_of(plain).await, ORIGINAL[6..10]);

    let same = album
        .get(&uri, &[part.clone(), (header::IF_RANGE, &tag)])
        .await;
    assert_eq!(same.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(bytes_of(same).await, ORIGINAL[6..10]);

    let other = album
        .get(&uri, &[part, (header::IF_RANGE, "\"other\"")])
        .await;
    assert_eq!(other.status(), StatusCode::OK);
    assert_eq!(bytes_of(other).await, ORIGINAL);
}

#[tokio::test]
async fn a_photo_gets_one_copy_for_the_screen() {
    let album = Album::new().await;
    let id = album.post("photo").await;
    let moment = format!("/api/moments/{id}");
    let before = json_of(album.get(&moment, &[]).await).await;
    assert_eq!(before["screen_url"], Value::Null);
    // Whoever asks for it anyway still sees the photo.
    let uri = format!("/api/media/{id}?variant=screen");
    assert_eq!(bytes_of(album.get(&uri, &[]).await).await, ORIGINAL);

    let answer = json_of(album.send_copy(&id, COPY).await).await;
    assert_eq!(answer["screen_url"], format!("https://album.test{uri}"));
    assert_eq!(answer["media_url"], before["media_url"]);
    let shown = album.get(&uri, &[]).await;
    assert_ne!(shown.headers()[header::CONTENT_TYPE], "image/webp");
    assert_eq!(bytes_of(shown).await, COPY);
    let frame = json_of(album.get("/api/slideshow", &[]).await).await;
    assert_eq!(frame[0]["has_screen"], true);
    // To save, there is only the original.
    let saved = album.get(&format!("/api/media/{id}?download=1"), &[]).await;
    assert_eq!(bytes_of(saved).await, ORIGINAL);

    // A slower phone does not change it.
    let slower = [COPY, b"later"].concat();
    json_of(album.send_copy(&id, slower).await).await;
    assert_eq!(bytes_of(album.get(&uri, &[]).await).await, COPY);
    assert_eq!(album.copies_in_drive(), 1);
}

#[tokio::test]
async fn a_shared_link_shows_the_copy() {
    let album = Album::new().await;
    let id = album.post("photo").await;
    let link = album.share(&id).await;
    let uri = format!("/api/media/{id}?share={}", link["token"].as_str().unwrap());
    let before = album.get(&uri, &[]).await;
    let old_tag = tag(&before);
    assert_eq!(bytes_of(before).await, ORIGINAL);

    album.send_copy(&id, COPY).await;
    let after = album.get(&uri, &[(header::IF_NONE_MATCH, &old_tag)]).await;
    assert_eq!(bytes_of(after).await, COPY);
}

#[tokio::test]
async fn only_the_family_sends_copies_and_only_pictures_of_photos() {
    let album = Album::new().await;
    let photo = album.post("photo").await;
    let video = album.post("video").await;

    let uri = format!("/api/moments/{photo}/screen");
    let stranger = call(&album.app, request("PUT", &uri, ""), COPY.into()).await;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    for body in [b"<svg/>".to_vec(), [COPY, &vec![0; 7 << 20]].concat()] {
        let refused = album.send_copy(&photo, body).await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    }
    let refused = album.send_copy(&video, COPY).await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    let gone = album.send_copy("m-gone", COPY).await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    assert_eq!(album.copies_in_drive(), 0);
}

#[tokio::test]
async fn the_copy_goes_with_its_photo() {
    let album = Album::new().await;
    let id = album.post("photo").await;
    album.send_copy(&id, COPY).await;
    album.state.storage.sync_album().await.unwrap();
    assert_eq!(album.copies_in_drive(), 1);

    album
        .send("DELETE", &format!("/api/moments/{id}"), Body::empty())
        .await;
    album.state.storage.sync_album().await.unwrap();
    assert_eq!(album.copies_in_drive(), 0);
    let gone = album
        .get(&format!("/api/media/{id}?variant=screen"), &[])
        .await;
    assert_eq!(
        gone.status(),
        StatusCode::NOT_FOUND,
        "{}",
        text_of(gone).await
    );
}
