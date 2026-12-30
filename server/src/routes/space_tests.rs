//! How full Google Drive is, as owners see it, with a fake Google Drive.

use axum::{Router, body::Body, http::StatusCode, response::Response};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::{Drive, Fault, start_fake_drive},
};
use crate::{state::AppState, storage::StorageCheck};

const GB: u64 = 1_000_000_000;

struct Album {
    drive: Drive,
    state: AppState,
    app: Router,
}

impl Album {
    async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        Album {
            app: build_router(state.clone()),
            drive,
            state,
        }
    }

    async fn ask(&self, member: &str) -> Response {
        let cookie = session_cookie(&self.state, Some(member), &format!("U-{member}")).await;
        call(
            &self.app,
            request("GET", "/api/space", &cookie),
            Body::empty(),
        )
        .await
    }

    /// Posts a video of that size and returns its id.
    async fn post_video(&self, content: &'static str) -> String {
        let cookie = session_cookie(&self.state, Some("taro"), "U-taro").await;
        let send = async |method: &str, uri: &str, body: Body| {
            json_of(call(&self.app, request(method, uri, &cookie), body).await).await
        };
        let init =
            json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": content.len() });
        let init = send("POST", "/api/uploads/init", Body::from(init.to_string())).await;
        let id = init["upload_id"].as_str().unwrap();
        send("PUT", &format!("/api/uploads/{id}/content"), content.into()).await;
        let commit = json!({
            "upload_id": id, "people": ["sora"], "caption": "",
            "notify_subscribers": false, "has_thumb": false,
        });
        let moment = send("POST", "/api/moments", Body::from(commit.to_string())).await;
        moment["id"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn owners_see_how_full_drive_is_and_what_the_album_holds_of_it() {
    let album = Album::new().await;
    {
        let mut drive = album.drive.lock();
        drive.space = Some((100 * GB, 40 * GB));
        drive.in_trash = 3 * GB;
    }
    album.post_video("0123456789").await;
    album.post_video("01234").await;
    // Sent, but never posted.
    let cookie = session_cookie(&album.state, Some("taro"), "U-taro").await;
    let init = json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": 1000 });
    let init_request = request("POST", "/api/uploads/init", &cookie);
    json_of(call(&album.app, init_request, Body::from(init.to_string())).await).await;

    assert_eq!(
        json_of(album.ask("hanako").await).await,
        json!({
            "available": true, "limit": 100 * GB, "used": 40 * GB, "trash": 3 * GB,
            "album": 15, "low": false,
        })
    );
    assert_eq!(album.ask("taro").await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_deleted_video_does_not_count_for_the_album() {
    let album = Album::new().await;
    let id = album.post_video("0123456789").await;
    let cookie = session_cookie(&album.state, Some("hanako"), "U-hanako").await;
    let req = request("DELETE", &format!("/api/moments/{id}"), &cookie);
    assert!(
        call(&album.app, req, Body::empty())
            .await
            .status()
            .is_success()
    );
    assert_eq!(json_of(album.ask("hanako").await).await["album"], 0);
}

#[tokio::test]
async fn it_is_low_when_the_owners_are_warned_and_never_without_a_limit() {
    for (space, low) in [
        (Some((100 * GB, 94 * GB)), false),
        (Some((100 * GB, 96 * GB)), true),
        // Over the limit, after a smaller plan.
        (Some((15 * GB, 40 * GB)), true),
        (None, false),
    ] {
        let album = Album::new().await;
        album.drive.lock().space = space;
        let answer = json_of(album.ask("hanako").await).await;
        assert_eq!(answer["low"], low, "{space:?}");
        assert_eq!(answer["limit"], json!(space.map(|(limit, _)| limit)));
    }
}

#[tokio::test]
async fn the_page_does_not_wait_for_google_every_time() {
    let album = Album::new().await;
    album.drive.lock().space = Some((100 * GB, 40 * GB));
    // The check for problems, every ten minutes.
    let check = album.state.storage.check().await;
    assert_eq!(
        check,
        Some(StorageCheck::Works {
            free: Some(60 * GB)
        })
    );
    // Not even when Google has an outage meanwhile.
    album.drive.lock().fault = Some(Fault::Refuse);
    for _ in 0..3 {
        let answer: Value = json_of(album.ask("hanako").await).await;
        assert_eq!(answer["used"], 40 * GB);
    }
    assert_eq!(album.drive.lock().asked_for_space, 1);
}

#[tokio::test]
async fn without_an_answer_from_google_there_are_no_numbers() {
    let album = Album::new().await;
    album.drive.lock().fault = Some(Fault::Refuse);
    assert!(album.ask("hanako").await.status().is_server_error());
}
