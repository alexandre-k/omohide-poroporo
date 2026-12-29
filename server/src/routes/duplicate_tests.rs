//! What the server says about picked files that the album may already have.

use axum::{Router, body::Body, http::StatusCode, response::Response};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::{Drive, fake_md5, start_fake_drive},
};

const TAKEN: i64 = 1_722_666_000;

struct Album {
    drive: Drive,
    app: Router,
    cookie: String,
}

impl Album {
    /// With one video in it.
    async fn new() -> (Self, String) {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        let app = build_router(state);
        let album = Album { drive, app, cookie };

        let init = json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": 5 });
        let init = json_of(album.post("/api/uploads/init", init).await).await;
        let put = init["media"]["fallback_url"].as_str().unwrap();
        let put = request("PUT", put, &album.cookie);
        json_of(call(&album.app, put, Body::from("video")).await).await;
        let commit = json!({
            "upload_id": init["upload_id"], "people": [], "caption": "", "duration_sec": 24,
            "notify_subscribers": false, "captured_at": TAKEN,
        });
        let moment = json_of(album.post("/api/moments", commit).await).await;
        (album, moment["id"].as_str().unwrap().to_string())
    }

    async fn post(&self, uri: &str, body: Value) -> Response {
        let req = request("POST", uri, &self.cookie);
        call(&self.app, req, Body::from(body.to_string())).await
    }

    async fn find(&self, files: Value) -> Value {
        let res = self.post("/api/uploads/duplicates", json!({ "files": files }));
        json_of(res.await).await["files"].clone()
    }
}

fn picked(size: i64, media_type: &str, captured_at: Option<i64>) -> Value {
    json!({ "size_bytes": size, "media_type": media_type, "captured_at": captured_at })
}

#[tokio::test]
async fn a_stored_file_is_named_by_size_and_by_time() {
    let (album, id) = Album::new().await;
    let image = format!("https://album.test/api/media/{id}?variant=thumb");
    let by_size = json!([{ "image_url": image, "md5": fake_md5(b"video") }]);
    let by_time = json!([{ "image_url": image, "duration_sec": 24 }]);
    let found = album
        .find(json!([
            picked(5, "video", None),
            picked(6, "video", Some(TAKEN)),
            picked(6, "photo", Some(TAKEN)),
            picked(0, "video", Some(TAKEN + 1)),
        ]))
        .await;
    assert_eq!(
        found,
        json!([
            { "same_size": by_size, "same_time": [] },
            { "same_size": [], "same_time": by_time },
            { "same_size": [], "same_time": [] },
            { "same_size": [], "same_time": [] },
        ])
    );
}

#[tokio::test]
async fn what_was_deleted_can_be_added_again() {
    let (album, id) = Album::new().await;
    let req = request("DELETE", &format!("/api/moments/{id}"), &album.cookie);
    json_of(call(&album.app, req, Body::empty()).await).await;
    let found = album.find(json!([picked(5, "video", Some(TAKEN))])).await;
    assert_eq!(found, json!([{ "same_size": [], "same_time": [] }]));
}

#[tokio::test]
async fn a_drive_error_hides_no_other_answer() {
    let (album, _) = Album::new().await;
    {
        let mut drive = album.drive.lock();
        let ids: Vec<String> = drive.nodes.keys().cloned().collect();
        drive.broken = ids;
    }
    let found = album.find(json!([picked(5, "video", Some(TAKEN))])).await;
    assert_eq!(found[0]["same_size"], json!([]));
    assert_eq!(found[0]["same_time"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn only_family_members_may_ask_and_not_for_too_much() {
    let (album, _) = Album::new().await;
    let files = json!({ "files": vec![picked(5, "video", None); 101] });
    let res = album.post("/api/uploads/duplicates", files).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let req = request("POST", "/api/uploads/duplicates", "");
    let res = call(&album.app, req, Body::from(r#"{"files":[]}"#)).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
