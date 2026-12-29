//! Files that the browser sends straight to Google Drive.

use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, Fault, start_fake_drive},
};
use crate::state::AppState;

const FILE: &[u8] = b"0123456789";
const SITE: &str = "https://album.test";

struct Phone {
    drive: Drive,
    state: AppState,
    app: Router,
    cookie: String,
}

impl Phone {
    async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        Phone {
            app: build_router(state.clone()),
            drive,
            state,
            cookie,
        }
    }

    async fn post(&self, uri: &str, body: Value) -> Response {
        let req = request("POST", uri, &self.cookie);
        call(&self.app, req, Body::from(body.to_string())).await
    }

    async fn init(&self) -> Value {
        let init =
            json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": FILE.len() });
        json_of(self.post("/api/uploads/init", init).await).await
    }

    async fn resume(&self, init: &Value) -> Value {
        let uri = format!(
            "/api/uploads/{}/resume",
            init["upload_id"].as_str().unwrap()
        );
        json_of(self.post(&uri, json!({})).await).await
    }

    async fn commit(&self, init: &Value) -> Response {
        let commit = json!({
            "upload_id": init["upload_id"], "people": ["sora"], "caption": "",
            "notify_subscribers": false, "has_thumb": false,
        });
        self.post("/api/moments", commit).await
    }

    /// What the page does: sends part of the file, from its own site.
    async fn send(&self, url: &Value, from: usize, to: usize) -> u16 {
        let range = format!("bytes {from}-{}/{}", to - 1, FILE.len());
        self.state
            .http
            .put(url.as_str().unwrap())
            .header(header::ORIGIN, SITE)
            .header(header::CONTENT_RANGE, range)
            .body(FILE[from..to].to_vec())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    }

    async fn assert_plays(&self, moment: &Value) {
        let uri = format!("/api/media/{}", moment["id"].as_str().unwrap());
        let res = call(&self.app, request("GET", &uri, &self.cookie), Body::empty()).await;
        assert_eq!(text_of(res).await.as_bytes(), FILE);
    }

    fn videos(&self) -> usize {
        let drive = self.drive.lock();
        drive
            .nodes
            .values()
            .filter(|n| n.mime == "video/mp4")
            .count()
    }
}

#[tokio::test]
async fn a_video_goes_to_drive_without_passing_the_server() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    assert_eq!(init["media"]["mode"], "direct");
    // Nothing that opens the rest of the Drive reaches the browser.
    assert!(!init.to_string().contains("at\"") && !init.to_string().contains("secret"));

    assert_eq!(
        phone
            .send(&init["media"]["upload_url"], 0, FILE.len())
            .await,
        200
    );
    let moment = json_of(phone.commit(&init).await).await;
    phone.assert_plays(&moment).await;

    // Posted again because the answer got lost.
    let again = json_of(phone.commit(&init).await).await;
    assert_eq!(moment["id"], again["id"]);

    phone.state.storage.sync_album().await.unwrap();
    let files = phone.drive.lock().files();
    assert_eq!(files.len(), 1);
    assert!(files[0].starts_with("おもひでぽろぽろ/そら/"), "{files:?}");
}

#[tokio::test]
async fn a_broken_upload_goes_on_where_it_stopped() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    assert_eq!(phone.resume(&init).await["received"], 0);
    phone.send(&init["media"]["upload_url"], 0, 4).await;

    let rest = phone.resume(&init).await;
    assert_eq!(
        (&rest["stored"], &rest["received"]),
        (&json!(false), &json!(4))
    );
    phone.send(&rest["upload_url"], 4, FILE.len()).await;
    // The browser may never hear that this was the last of it.
    assert_eq!(phone.resume(&init).await["stored"], true);
    let moment = json_of(phone.commit(&init).await).await;
    phone.assert_plays(&moment).await;
    assert_eq!(phone.resume(&init).await["stored"], true);
}

#[tokio::test]
async fn an_upload_drive_forgot_starts_over_and_is_stored_once() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    phone.send(&init["media"]["upload_url"], 0, 4).await;
    phone.drive.lock().forget_sessions();

    let fresh = phone.resume(&init).await;
    assert_eq!(fresh["received"], 0);
    phone.send(&fresh["upload_url"], 0, FILE.len()).await;
    // Now the finished one is forgotten, but the file is there.
    phone.drive.lock().forget_sessions();
    assert_eq!(phone.resume(&init).await["stored"], true);
    json_of(phone.commit(&init).await).await;
    assert_eq!(phone.videos(), 1);
}

#[tokio::test]
async fn a_file_that_did_not_arrive_whole_is_not_posted() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    assert_eq!(phone.commit(&init).await.status(), StatusCode::BAD_REQUEST);
    phone.send(&init["media"]["upload_url"], 0, 4).await;
    assert_eq!(phone.commit(&init).await.status(), StatusCode::BAD_REQUEST);

    // Drive has a file under the right id, but not the one that was announced.
    phone.drive.lock().spoil_uploads = true;
    let init = phone.init().await;
    phone
        .send(&init["media"]["upload_url"], 0, FILE.len())
        .await;
    assert_eq!(phone.commit(&init).await.status(), StatusCode::BAD_REQUEST);
    let moments = call(
        &phone.app,
        request("GET", "/api/moments", &phone.cookie),
        Body::empty(),
    );
    assert_eq!(json_of(moments.await).await["total"], 0);
}

#[tokio::test]
async fn a_drive_error_can_be_tried_again() {
    let phone = Phone::new().await;
    phone.init().await;
    phone.drive.lock().fault = Some(Fault::Refuse);
    let init = json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": 10 });
    let refused = phone.post("/api/uploads/init", init).await;
    assert_eq!(refused.status(), StatusCode::BAD_GATEWAY);
    phone.drive.lock().fault = None;
    phone.init().await;
}

#[tokio::test]
async fn only_who_started_an_upload_gets_its_address() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    let taro = session_cookie(&phone.state, Some("taro"), "U2").await;
    let uri = format!(
        "/api/uploads/{}/resume",
        init["upload_id"].as_str().unwrap()
    );
    for (cookie, status) in [
        (taro.as_str(), StatusCode::FORBIDDEN),
        ("", StatusCode::UNAUTHORIZED),
    ] {
        let res = call(&phone.app, request("POST", &uri, cookie), Body::empty()).await;
        assert_eq!(res.status(), status);
        assert!(!text_of(res).await.contains("session"));
    }
}

#[tokio::test]
async fn a_browser_that_cannot_reach_drive_sends_through_the_server() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    let url = init["media"]["fallback_url"].as_str().unwrap();
    let put = request("PUT", url, &phone.cookie).header(header::CONTENT_LENGTH, FILE.len());
    json_of(call(&phone.app, put, Body::from(FILE)).await).await;
    let moment = json_of(phone.commit(&init).await).await;
    phone.assert_plays(&moment).await;
    assert_eq!(phone.videos(), 1);
}

#[tokio::test]
async fn files_never_posted_go_to_the_trash_after_a_week() {
    let phone = Phone::new().await;
    let sent = async || {
        let init = phone.init().await;
        phone
            .send(&init["media"]["upload_url"], 0, FILE.len())
            .await;
        init
    };
    let posted = json_of(phone.commit(&sent().await).await).await;
    sent().await;
    phone.init().await;
    let make_older = "UPDATE uploads SET created_at = created_at - 8 * 86400";
    sqlx::query(make_older)
        .execute(&phone.state.db)
        .await
        .unwrap();
    let recent = sent().await;

    phone.state.storage.sync_album().await.unwrap();
    assert_eq!(
        phone.drive.lock().files().len(),
        2,
        "the posted and the recent one"
    );
    phone.assert_plays(&posted).await;
    json_of(phone.commit(&recent).await).await;
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM uploads")
        .fetch_one(&phone.state.db)
        .await
        .unwrap();
    assert_eq!(left, 2);
}

/// On a bad connection the page gives up waiting and asks again while the server is still at it.
#[tokio::test]
async fn the_same_post_arriving_several_times_at_once_is_posted_once() {
    let phone = Phone::new().await;
    let init = phone.init().await;
    phone
        .send(&init["media"]["upload_url"], 0, FILE.len())
        .await;
    let answers = futures_util::future::join_all((0..6).map(|_| phone.commit(&init))).await;
    let mut ids = Vec::new();
    for answer in answers {
        ids.push(json_of(answer).await["id"].clone());
    }
    assert!(ids.iter().all(|id| *id == ids[0]), "{ids:?}");
    let posts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moments")
        .fetch_one(&phone.state.db)
        .await
        .unwrap();
    assert_eq!(posts, 1);
}
