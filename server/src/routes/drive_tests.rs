//! Upload and playback through the API with Google Drive as the storage backend.

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::json;

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::start_fake_drive,
};

#[tokio::test]
async fn photo_larger_than_2mb_reaches_drive_and_plays_back() {
    let (base, drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);
    let req = |method: &str, uri: &str| request(method, uri, &cookie);
    let photo: Vec<u8> = (0..5 * 1024 * 1024).map(|i| (i % 251) as u8).collect();

    let init = json_of(
        call(
            &app,
            req("POST", "/api/uploads/init"),
            Body::from(r#"{"mime_type":"image/jpeg","media_type":"photo"}"#),
        )
        .await,
    )
    .await;
    assert_eq!(init["backend"], "gdrive");
    assert_eq!(init["media"]["mode"], "proxy");

    let upload_url = init["media"]["upload_url"].as_str().unwrap();
    let put = req("PUT", upload_url).header(header::CONTENT_LENGTH, photo.len());
    let stored = json_of(call(&app, put, Body::from(photo.clone())).await).await;
    let file_id = stored["object_key"].as_str().unwrap().to_string();
    {
        let drive = drive.lock();
        assert_eq!(drive.nodes[&file_id].content, photo);
        // Not posted yet, so it waits out of sight of the people's folders.
        let path = drive.path(&file_id);
        assert!(path.starts_with("おもひでぽろぽろ/アプリ用データ/投稿前/"));
        assert!(path.ends_with(".jpg"));
    }

    let commit = json!({
        "upload_id": init["upload_id"], "people": ["sora", "nobody"], "caption": "", "notify_subscribers": false
    });
    let moment = json_of(
        call(
            &app,
            req("POST", "/api/moments"),
            Body::from(commit.to_string()),
        )
        .await,
    )
    .await;
    assert_eq!(moment["people"], json!(["sora"]));
    let media = format!("/api/media/{}", moment["id"].as_str().unwrap());
    let part = call(
        &app,
        req("GET", &media).header(header::RANGE, "bytes=0-9"),
        Body::empty(),
    )
    .await;
    assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        part.headers()[header::CONTENT_RANGE],
        format!("bytes 0-9/{}", photo.len())
    );
    assert_eq!(
        to_bytes(part.into_body(), usize::MAX).await.unwrap(),
        photo[..10]
    );
}

#[tokio::test]
async fn a_video_without_a_preview_can_be_posted() {
    let (base, _drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);
    let req = |method: &str, uri: &str| request(method, uri, &cookie);

    // The browser reserves a thumbnail before it knows whether it can make one.
    let init = json!({ "mime_type": "video/quicktime", "media_type": "video", "thumb_mime_type": "image/jpeg" });
    let init = call(
        &app,
        req("POST", "/api/uploads/init"),
        Body::from(init.to_string()),
    )
    .await;
    let init = json_of(init).await;
    let put = req("PUT", init["media"]["upload_url"].as_str().unwrap());
    json_of(call(&app, put, "the video".into()).await).await;
    let commit = json!({
        "upload_id": init["upload_id"], "people": [], "caption": "", "notify_subscribers": false,
        "has_thumb": false
    });
    let commit = call(&app, req("POST", "/api/moments"), commit.to_string().into()).await;
    let moment = json_of(commit).await;

    assert_eq!(moment["has_preview"], false);
}

#[tokio::test]
async fn web_ui_is_served_next_to_the_api() {
    let dir = std::env::temp_dir().join(format!("omohide-ui-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<title>album</title>").unwrap();
    std::fs::write(dir.join("assets/index-a1.js"), "1").unwrap();
    std::fs::write(dir.join("sw.js"), "1").unwrap();
    let app = build_router(test_state("http://unused", dir.to_str()).await);
    let get = |uri: &str| Request::builder().uri(uri);

    // LINE Login sends people back to this address.
    let home = call(&app, get("/?onboarding=1"), Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    assert_eq!(home.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        to_bytes(home.into_body(), 100).await.unwrap(),
        "<title>album</title>"
    );
    for (path, caching) in [
        ("/assets/index-a1.js", "public, max-age=31536000, immutable"),
        // An update may bring it a moment later.
        ("/assets/index-b2.js", "no-store"),
        ("/sw.js", "no-cache"),
        ("/index.html", "no-store"),
    ] {
        let file = call(&app, get(path), Body::empty()).await;
        assert_eq!(file.headers()[header::CACHE_CONTROL], caching, "{path}");
    }

    assert_eq!(
        json_of(call(&app, get("/healthz"), Body::empty()).await).await["ok"],
        true
    );
    let missing = call(&app, get("/api/nope"), Body::empty()).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}
