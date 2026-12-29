//! Upload and playback through the API with Google Drive as the storage backend,
//! against a small in-process fake of the Drive v3 endpoints the server calls.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, Request, StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
};

#[derive(Default)]
struct FakeDrive {
    base: String,
    /// (id, name, parent) of every folder and file created
    created: Vec<(String, String, String)>,
    content: HashMap<String, Bytes>,
}

type Shared = Arc<Mutex<FakeDrive>>;

fn record(drive: &mut FakeDrive, meta: &Value) -> String {
    let id = format!("drive-{}", drive.created.len() + 1);
    drive.created.push((
        id.clone(),
        meta["name"].as_str().unwrap().to_string(),
        meta["parents"][0].as_str().unwrap().to_string(),
    ));
    id
}

async fn start_fake_drive() -> (String, Shared) {
    let shared: Shared = Arc::default();
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({ "access_token": "at", "expires_in": 3600 })) }),
        )
        .route(
            "/drive/v3/files",
            get(|| async { Json(json!({ "files": [] })) }).post(
                |State(s): State<Shared>, Json(meta): Json<Value>| async move {
                    Json(json!({ "id": record(&mut s.lock().unwrap(), &meta) }))
                },
            ),
        )
        .route(
            "/upload/drive/v3/files",
            post(
                |State(s): State<Shared>, Json(meta): Json<Value>| async move {
                    let mut drive = s.lock().unwrap();
                    let id = record(&mut drive, &meta);
                    [(header::LOCATION, format!("{}/session/{id}", drive.base))]
                },
            ),
        )
        .route(
            "/session/{id}",
            put(
                |State(s): State<Shared>, Path(id): Path<String>, body: Bytes| async move {
                    s.lock().unwrap().content.insert(id.clone(), body);
                    Json(json!({ "id": id }))
                },
            ),
        )
        .route(
            "/drive/v3/files/{id}",
            get(
                |State(s): State<Shared>, Path(id): Path<String>, headers: HeaderMap| async move {
                    let data = s.lock().unwrap().content[&id].clone();
                    if headers.get(header::RANGE).is_some_and(|r| r == "bytes=0-9") {
                        let range = format!("bytes 0-9/{}", data.len());
                        return (
                            StatusCode::PARTIAL_CONTENT,
                            [(header::CONTENT_RANGE, range)],
                            data.slice(0..10),
                        )
                            .into_response();
                    }
                    data.into_response()
                },
            ),
        )
        .layer(DefaultBodyLimit::disable())
        .with_state(shared.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    shared.lock().unwrap().base = base.clone();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, shared)
}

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
        let drive = drive.lock().unwrap();
        assert_eq!(drive.content[&file_id], photo);
        // One month folder in the Drive root, with the photo inside it.
        let (folder, file) = (&drive.created[0], &drive.created[1]);
        assert_eq!(folder.2, "root");
        assert_eq!((&file.0, &file.2), (&file_id, &folder.0));
        assert!(file.1.ends_with(".jpg"));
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
async fn web_ui_is_served_next_to_the_api() {
    let dir = std::env::temp_dir().join(format!("omohide-ui-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<title>album</title>").unwrap();
    let app = build_router(test_state("http://unused", dir.to_str()).await);
    let get = |uri: &str| Request::builder().uri(uri);

    // LINE Login sends people back to this address.
    let home = call(&app, get("/?onboarding=1"), Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    assert_eq!(home.headers()[header::CACHE_CONTROL], "no-cache");
    assert_eq!(
        to_bytes(home.into_body(), 100).await.unwrap(),
        "<title>album</title>"
    );

    assert_eq!(
        json_of(call(&app, get("/healthz"), Body::empty()).await).await["ok"],
        true
    );
    let missing = call(&app, get("/api/nope"), Body::empty()).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}
