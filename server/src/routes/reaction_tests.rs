//! Hearts and comments: who may see, give and delete them, and the news they make.

use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
};
use crate::state::AppState;

struct Album {
    state: AppState,
    app: Router,
    /// The owner.
    hanako: String,
    /// Posted the photo m-1 and the video m-2.
    taro: String,
}

async fn album() -> Album {
    let state = test_state("http://unused", None).await;
    sqlx::raw_sql(
        "INSERT INTO members (id, short_name, full_name, role, created_at)
           VALUES ('jiro', 'じろう', '見本 次郎', 'member', 1);
         INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
           VALUES ('m-1', 'taro', 'photo', '海', '海', 'gdrive', 'k1', 'image/jpeg', 1, 1),
                  ('m-2', 'taro', 'video', '山', '山', 'gdrive', 'k2', 'video/mp4', 2, 2);
         INSERT INTO moment_people VALUES ('m-1', 'sora'), ('m-2', 'sora');",
    )
    .execute(&state.db)
    .await
    .unwrap();
    Album {
        hanako: session_cookie(&state, Some("hanako"), "U-hanako").await,
        taro: session_cookie(&state, Some("taro"), "U-taro").await,
        app: build_router(state.clone()),
        state,
    }
}

impl Album {
    async fn send(&self, method: &str, uri: &str, cookie: &str) -> Value {
        json_of(call(&self.app, request(method, uri, cookie), Body::empty()).await).await
    }

    async fn status(&self, method: &str, uri: &str, cookie: &str) -> StatusCode {
        call(&self.app, request(method, uri, cookie), Body::empty())
            .await
            .status()
    }

    async fn try_comment(
        &self,
        moment: &str,
        cookie: &str,
        body: &str,
    ) -> axum::response::Response {
        call(
            &self.app,
            request("POST", &format!("/api/moments/{moment}/comments"), cookie),
            Body::from(json!({ "body": body }).to_string()),
        )
        .await
    }

    async fn comment(&self, moment: &str, cookie: &str, body: &str) -> Value {
        json_of(self.try_comment(moment, cookie, body).await).await
    }

    async fn news(&self, cookie: &str) -> Vec<Value> {
        let news = self.send("GET", "/api/notifications", cookie).await;
        news.as_array().unwrap().clone()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_heart_is_given_once_and_can_be_taken_back() {
    let album = album().await;
    let heart = "/api/moments/m-1/heart";

    album.send("PUT", heart, &album.hanako).await;
    let mine = album.send("PUT", heart, &album.hanako).await;
    assert_eq!(mine["hearted"], true);
    assert_eq!(mine["heart_names"], json!([]));
    let seen = album
        .send("GET", "/api/reactions?moments=m-1,m-2", &album.taro)
        .await;
    assert_eq!(seen["m-1"]["hearted"], false);
    assert_eq!(seen["m-1"]["heart_names"], json!(["はなこ"]));
    assert_eq!(seen["m-2"]["heart_names"], json!([]));

    let after = album.send("DELETE", heart, &album.hanako).await;
    assert_eq!(after["hearted"], false);
    assert_eq!(album.count("hearts").await, 0);
    let gone = "/api/moments/m-gone/heart";
    assert_eq!(
        album.status("PUT", gone, &album.hanako).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn comments_are_deleted_by_their_author_or_an_owner_only() {
    let album = album().await;
    let jiro = session_cookie(&album.state, Some("jiro"), "U-jiro").await;

    album.comment("m-1", &album.hanako, " かわいい！\n").await;
    let seen = album.comment("m-1", &jiro, "いいね").await;
    let comments = seen["comments"].as_array().unwrap();
    assert_eq!(comments[0]["body"], "かわいい！");
    assert_eq!(comments[0]["author_name"], "はなこ");
    assert_eq!(comments[0]["can_delete"], false);
    assert_eq!(comments[1]["body"], "いいね");
    assert_eq!(comments[1]["can_delete"], true);

    let by_hanako = format!("/api/comments/{}", comments[0]["id"].as_str().unwrap());
    let by_jiro = format!("/api/comments/{}", comments[1]["id"].as_str().unwrap());
    // Not even the poster of the photo.
    assert_eq!(
        album.status("DELETE", &by_jiro, &album.taro).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        album.status("DELETE", &by_hanako, &jiro).await,
        StatusCode::FORBIDDEN
    );
    let left = album.send("DELETE", &by_jiro, &album.hanako).await;
    assert_eq!(left["comments"].as_array().unwrap().len(), 1);
    album.send("DELETE", &by_hanako, &album.hanako).await;
    assert_eq!(album.count("comments").await, 0);
    assert_eq!(
        album.status("DELETE", &by_hanako, &album.hanako).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn empty_and_overlong_comments_are_refused() {
    let album = album().await;
    for body in ["", " \n　", &"あ".repeat(501)] {
        let res = album.try_comment("m-1", &album.hanako, body).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }
    album.comment("m-1", &album.hanako, &"あ".repeat(500)).await;
    let gone = album.try_comment("m-gone", &album.hanako, "あ").await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn strangers_and_share_links_get_nothing() {
    let album = album().await;
    let stranger = session_cookie(&album.state, None, "U-stranger").await;
    album.comment("m-1", &album.hanako, "ないしょ").await;
    album
        .send("PUT", "/api/moments/m-1/heart", &album.hanako)
        .await;

    let share = json!({ "scope": "moment", "target_ids": ["m-1"] }).to_string();
    let share = json_of(
        call(
            &album.app,
            request("POST", "/api/shares", &album.taro),
            Body::from(share),
        )
        .await,
    )
    .await;
    let token = share["token"].as_str().unwrap();
    let open = async |cookie: &str| {
        let req = request("GET", &format!("/api/s/{token}"), cookie);
        call(&album.app, req, Body::empty()).await
    };
    assert_eq!(open(&stranger).await.status(), StatusCode::FORBIDDEN);
    let shared = open(&album.taro).await;
    assert_eq!(shared.status(), StatusCode::OK);
    let shared = text_of(shared).await;
    assert!(shared.contains("m-1"));
    assert!(!shared.contains("ないしょ") && !shared.contains("はなこ"));

    for (cookie, refused) in [
        ("", StatusCode::UNAUTHORIZED),
        (stranger.as_str(), StatusCode::FORBIDDEN),
    ] {
        for (method, uri) in [
            ("GET", format!("/api/reactions?moments=m-1&share={token}")),
            ("PUT", format!("/api/moments/m-1/heart?share={token}")),
            ("DELETE", format!("/api/moments/m-1/heart?share={token}")),
            ("DELETE", format!("/api/comments/c-1?share={token}")),
        ] {
            assert_eq!(album.status(method, &uri, cookie).await, refused, "{uri}");
        }
        let res = album.try_comment("m-1", cookie, "だれ？").await;
        assert_eq!(res.status(), refused);
    }
    assert_eq!(album.count("comments").await, 1);
}

#[tokio::test]
async fn only_the_poster_gets_news_and_it_goes_with_the_comment() {
    let album = album().await;
    album.comment("m-1", &album.taro, "自分の写真").await;
    assert!(album.news(&album.taro).await.is_empty());

    let seen = album.comment("m-2", &album.hanako, "きれい").await;
    let news = album.news(&album.taro).await;
    assert_eq!(news.len(), 1);
    assert_eq!(news[0]["kind"], "comment");
    assert_eq!(news[0]["comment"], "きれい");
    assert_eq!(news[0]["author_name"], "見本 花子");
    assert_eq!(news[0]["media_label"], "動画");
    assert_eq!(news[0]["moment_id"], "m-2");
    assert_eq!(news[0]["unread"], true);
    assert!(album.news(&album.hanako).await.is_empty());

    let id = seen["comments"][0]["id"].as_str().unwrap();
    album
        .send("DELETE", &format!("/api/comments/{id}"), &album.hanako)
        .await;
    assert!(album.news(&album.taro).await.is_empty());
}

#[tokio::test]
async fn the_hearts_of_one_photo_share_one_piece_of_news() {
    let album = album().await;
    let jiro = session_cookie(&album.state, Some("jiro"), "U-jiro").await;
    let heart = "/api/moments/m-1/heart";

    album.send("PUT", heart, &album.taro).await;
    assert!(album.news(&album.taro).await.is_empty());

    album.send("PUT", heart, &album.hanako).await;
    album
        .send("POST", "/api/notifications/read-all", &album.taro)
        .await;
    assert_eq!(album.news(&album.taro).await[0]["unread"], false);

    album.send("PUT", heart, &jiro).await;
    let news = album.news(&album.taro).await;
    assert_eq!(news.len(), 1);
    assert_eq!(news[0]["kind"], "hearts");
    assert_eq!(news[0]["author_name"], "見本 次郎");
    assert_eq!(news[0]["other_hearts"], 1);
    assert_eq!(news[0]["unread"], true);

    album.send("DELETE", heart, &jiro).await;
    let news = album.news(&album.taro).await;
    assert_eq!(news[0]["author_name"], "見本 花子");
    assert_eq!(news[0]["other_hearts"], 0);
    album.send("DELETE", heart, &album.hanako).await;
    assert!(album.news(&album.taro).await.is_empty());
}

#[tokio::test]
async fn everything_goes_away_with_the_photo() {
    let album = album().await;
    album.comment("m-1", &album.hanako, "いいね").await;
    album
        .send("PUT", "/api/moments/m-1/heart", &album.hanako)
        .await;
    assert_eq!(album.count("notifications").await, 2);

    sqlx::query("DELETE FROM moments WHERE id = 'm-1'")
        .execute(&album.state.db)
        .await
        .unwrap();
    for table in ["hearts", "comments", "notifications"] {
        assert_eq!(album.count(table).await, 0, "{table}");
    }
}
