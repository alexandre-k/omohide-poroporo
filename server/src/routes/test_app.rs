//! An app on a temporary database, for the route tests.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header, request::Builder},
    response::Response,
};
use serde_json::Value;
use tower::ServiceExt;

use crate::{
    auth::session::{SESSION_COOKIE_NAME, create_session},
    config::{Config, GDriveConfig, LineConfig, StorageBackendKind, hash_invite_code},
    db,
    notify::NotificationDispatcher,
    state::AppState,
    storage::gdrive::GDriveStorage,
};

pub const INVITE_CODE: &str = "test-code";

pub async fn test_state(drive_base: &str, static_dir: Option<&str>) -> AppState {
    let gdrive = GDriveConfig {
        client_id: "id".into(),
        client_secret: "secret".into(),
        refresh_token: "refresh".into(),
        root_folder_id: "root".into(),
        encryption_keys: None,
        viewer_key: None,
    };
    let config = Arc::new(Config {
        bind_addr: String::new(),
        database_url: String::new(),
        frontend_origin: "https://album.test".into(),
        api_base_url: "https://album.test".into(),
        cookie_domain: None,
        cookie_secure: true,
        session_secret: "test".into(),
        session_ttl_days: 1,
        share_link_max_days: 1,
        family_name: "見本家".into(),
        family_members: Some(
            "hanako, owner, はなこ, 見本 花子\n\
             taro, member, たろう, 見本 太郎\n\
             sora, album, そら, 見本 そら"
                .into(),
        ),
        family_invite_code_hash: hash_invite_code(INVITE_CODE),
        storage_backend: StorageBackendKind::GDrive,
        line: LineConfig {
            channel_id: String::new(),
            channel_secret: String::new(),
            redirect_uri: String::new(),
            messaging_channel_access_token: None,
        },
        gdrive: Some(gdrive.clone()),
        s3: None,
        ntfy: None,
        static_dir: static_dir.map(str::to_string),
        metrics_addr: None,
        version: String::new(),
    });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let db_file = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    let db = db::init_pool(
        &format!("sqlite://{}?mode=rwc", db_file.display()),
        config.family_members.as_deref(),
    )
    .await
    .unwrap();
    AppState {
        storage: Arc::new(
            GDriveStorage::new(gdrive, http.clone(), db.clone()).with_base_url(drive_base),
        ),
        notifier: Arc::new(NotificationDispatcher::from_config(
            &config,
            http.clone(),
            db.clone(),
        )),
        db,
        config,
        http,
        join_limiter: Arc::default(),
        pairing: Arc::default(),
        album_sync: Arc::default(),
        new_files: Arc::default(),
        cleaned_videos: Arc::default(),
    }
}

/// The Cookie header of a browser signed in with LINE, linked to a member or not yet.
pub async fn session_cookie(
    state: &AppState,
    member_id: Option<&str>,
    line_user_id: &str,
) -> String {
    let token = create_session(state, member_id, line_user_id, "LINE name", "")
        .await
        .unwrap();
    format!("{SESSION_COOKIE_NAME}={token}")
}

pub fn request(method: &str, uri: &str, cookie: &str) -> Builder {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
}

pub async fn call(app: &Router, req: Builder, body: Body) -> Response {
    app.clone().oneshot(req.body(body).unwrap()).await.unwrap()
}

pub async fn text_of(res: Response) -> String {
    String::from_utf8(
        to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

pub async fn json_of(res: Response) -> Value {
    assert_eq!(res.status(), StatusCode::OK);
    serde_json::from_str(&text_of(res).await).unwrap()
}
