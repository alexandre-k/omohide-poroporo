//! Videos that were posted without a preview, and the preview that comes later.

use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, start_fake_drive},
};

const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];
const WEBP: &[u8] = b"RIFF\x04\0\0\0WEBPpicture";

struct Album {
    app: Router,
    drive: Drive,
    cookie: String,
}

impl Album {
    async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        Self {
            app: build_router(state),
            drive,
            cookie,
        }
    }

    async fn post(&self, media_type: &str, mime: &str, preview: Option<&'static [u8]>) -> Value {
        let send = |method, uri: String, body: Body| {
            let req = request(method, &uri, &self.cookie);
            async { json_of(call(&self.app, req, body).await).await }
        };
        let init =
            json!({ "mime_type": mime, "media_type": media_type, "thumb_mime_type": "image/webp" });
        let init = send("POST", "/api/uploads/init".into(), init.to_string().into()).await;
        let url = |target: &str| init[target]["upload_url"].as_str().unwrap().to_string();
        send("PUT", url("media"), "the original".into()).await;
        if let Some(preview) = preview {
            send("PUT", url("thumb"), preview.into()).await;
        }
        let commit = json!({
            "upload_id": init["upload_id"], "people": [], "caption": "",
            "notify_subscribers": false, "has_thumb": preview.is_some(),
        });
        send("POST", "/api/moments".into(), commit.to_string().into()).await
    }

    async fn get(&self, uri: &str) -> axum::response::Response {
        let uri = uri.trim_start_matches("https://album.test");
        call(&self.app, request("GET", uri, &self.cookie), Body::empty()).await
    }

    async fn send_preview(&self, id: &Value, body: impl Into<Body>) -> axum::response::Response {
        let uri = format!("/api/moments/{}/preview", id.as_str().unwrap());
        let req = request("PUT", &uri, &self.cookie);
        call(&self.app, req, body.into()).await
    }

    fn previews_in_drive(&self) -> usize {
        let files = self.drive.lock().files();
        files.iter().filter(|f| f.contains("サムネイル")).count()
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

#[tokio::test]
async fn a_video_without_a_preview_says_so_and_never_sends_itself_as_one() {
    let album = Album::new().await;
    let video = album.post("video", "video/quicktime", None).await;

    assert_eq!(video["has_preview"], false);
    let preview = album.get(text(&video["image_url"])).await;
    assert_eq!(preview.status(), StatusCode::NOT_FOUND);
    // It still plays.
    let original = album.get(text(&video["media_url"])).await;
    assert_eq!(text_of(original).await, "the original");
}

#[tokio::test]
async fn a_photo_stands_in_for_its_own_preview() {
    let album = Album::new().await;
    let photo = album.post("photo", "image/heic", None).await;

    assert_eq!(photo["has_preview"], true);
    let preview = album.get(text(&photo["image_url"])).await;
    assert_eq!(text_of(preview).await, "the original");
    let refused = album.send_preview(&photo["id"], JPEG).await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_preview_made_later_is_there_for_everyone() {
    let album = Album::new().await;
    let video = album.post("video", "video/quicktime", None).await;

    let answer = json_of(album.send_preview(&video["id"], JPEG).await).await;
    assert_eq!(answer["has_preview"], true);
    assert_ne!(answer["image_url"], video["image_url"]);
    assert_eq!(answer["media_url"], video["media_url"]);

    let again = json_of(
        album
            .get(&format!("/api/moments/{}", text(&video["id"])))
            .await,
    )
    .await;
    assert_eq!(again["image_url"], answer["image_url"]);
    let preview = album.get(text(&answer["image_url"])).await;
    assert_eq!(preview.status(), StatusCode::OK);
    assert_eq!(album.previews_in_drive(), 1);
}

#[tokio::test]
async fn a_new_preview_takes_the_place_of_a_black_one() {
    let album = Album::new().await;
    let video = album.post("video", "video/mp4", Some(WEBP)).await;
    assert_eq!(video["has_preview"], true);

    let answer = json_of(album.send_preview(&video["id"], JPEG).await).await;
    // Another address, or browsers would show the old one for a day.
    assert_ne!(answer["image_url"], video["image_url"]);
    assert_eq!(album.previews_in_drive(), 1);
}

#[tokio::test]
async fn only_the_family_can_send_a_preview_and_only_a_picture() {
    let album = Album::new().await;
    let video = album.post("video", "video/mp4", None).await;

    let uri = format!("/api/moments/{}/preview", text(&video["id"]));
    let stranger = call(&album.app, request("PUT", &uri, ""), JPEG.into()).await;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    for body in [
        b"<svg/>".to_vec(),
        Vec::new(),
        [JPEG, &vec![0; 3 << 20]].concat(),
    ] {
        let refused = album.send_preview(&video["id"], body).await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    }
    let gone = album.send_preview(&json!("m-gone"), JPEG).await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    assert_eq!(album.previews_in_drive(), 0);
    let preview = album.get(text(&video["image_url"])).await;
    assert_eq!(preview.status(), StatusCode::NOT_FOUND);
}
