//! Who gets to see the family's names, and joining as one of them.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{INVITE_CODE, call, json_of, request, session_cookie, test_state, text_of},
};

const PRIVATE: [&str; 6] = ["見本", "はなこ", "たろう", "そら", "hanako", "taro"];

fn code_body(code: &str) -> Body {
    Body::from(json!({ "invite_code": code, "member_id": "taro" }).to_string())
}

#[tokio::test]
async fn names_stay_hidden_until_the_invite_code_is_given() {
    let state = test_state("http://unused", None).await;
    let stranger = session_cookie(&state, None, "U-stranger").await;
    let app = build_router(state);

    for cookie in ["", stranger.as_str()] {
        for (method, uri) in [
            ("GET", "/api/auth/me"),
            ("GET", "/api/family"),
            ("GET", "/api/albums/hanako"),
            ("GET", "/api/moments"),
            ("GET", "/api/moments/m-1"),
            ("GET", "/api/notifications"),
            ("GET", "/api/subscribers"),
            ("POST", "/api/auth/join/options"),
            ("POST", "/api/auth/join"),
        ] {
            let body = if method == "POST" {
                code_body("wrong")
            } else {
                Body::empty()
            };
            let text = text_of(call(&app, request(method, uri, cookie), body).await).await;
            for name in PRIVATE {
                assert!(!text.contains(name), "{method} {uri} shows {name}: {text}");
            }
        }
    }
}

#[tokio::test]
async fn joining_with_the_code_links_the_chosen_member() {
    let state = test_state("http://unused", None).await;
    let me = session_cookie(&state, None, "U-me").await;
    let other = session_cookie(&state, None, "U-other").await;
    let app = build_router(state);
    let post = |uri: &str, cookie: &str| request("POST", uri, cookie);

    let options = json_of(
        call(
            &app,
            post("/api/auth/join/options", &me),
            code_body(INVITE_CODE),
        )
        .await,
    )
    .await;
    assert_eq!(options["family_name"], "見本家");
    let ids: Vec<_> = options["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["id"].as_str().unwrap(), m["taken"].as_bool().unwrap()))
        .collect();
    assert_eq!(ids, [("hanako", false), ("taro", false)]);

    let join = json!({ "invite_code": INVITE_CODE, "member_id": "sora" }).to_string();
    let no_login = call(&app, post("/api/auth/join", &me), Body::from(join)).await;
    assert_eq!(no_login.status(), StatusCode::BAD_REQUEST);

    json_of(call(&app, post("/api/auth/join", &me), code_body(INVITE_CODE)).await).await;
    let profile =
        json_of(call(&app, request("GET", "/api/auth/me", &me), Body::empty()).await).await;
    assert_eq!(profile["member"]["full_name"], "見本 太郎");
    let family = json_of(call(&app, request("GET", "/api/family", &me), Body::empty()).await).await;
    assert_eq!(family["members"].as_array().unwrap().len(), 3);
    assert_eq!(family["moment_count"], 0);

    let taken = call(&app, post("/api/auth/join", &other), code_body(INVITE_CODE)).await;
    assert_eq!(taken.status(), StatusCode::FORBIDDEN);
    let options = json_of(
        call(
            &app,
            post("/api/auth/join/options", &other),
            code_body(INVITE_CODE),
        )
        .await,
    )
    .await;
    assert_eq!(options["members"][1]["taken"], true);
}

#[tokio::test]
async fn wrong_codes_are_limited_per_line_account() {
    let state = test_state("http://unused", None).await;
    let guesser = session_cookie(&state, None, "U-guess").await;
    let relative = session_cookie(&state, None, "U-relative").await;
    let app = build_router(state);
    let options = |cookie: &str, code: &str| {
        (
            request("POST", "/api/auth/join/options", cookie),
            code_body(code),
        )
    };

    for _ in 0..10 {
        let (req, body) = options(&guesser, "wrong");
        assert_eq!(call(&app, req, body).await.status(), StatusCode::FORBIDDEN);
    }
    let (req, body) = options(&guesser, INVITE_CODE);
    assert_eq!(
        call(&app, req, body).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    let (req, body) = options(&relative, INVITE_CODE);
    assert_eq!(call(&app, req, body).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_share_link_shows_the_photo_but_not_who_is_in_the_family() {
    let state = test_state("http://unused", None).await;
    let me = session_cookie(&state, Some("hanako"), "U-me").await;
    sqlx::raw_sql(
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
           VALUES ('m-1', 'hanako', 'photo', '海', '海', 'gdrive', 'k', 'image/jpeg', 1, 1);
         INSERT INTO moment_people VALUES ('m-1', 'sora');",
    )
    .execute(&state.db)
    .await
    .unwrap();
    let app = build_router(state);

    let share = json!({ "scope": "moment", "target_ids": ["m-1"] }).to_string();
    let share: Value =
        json_of(call(&app, request("POST", "/api/shares", &me), Body::from(share)).await).await;
    let uri = format!("/api/s/{}", share["token"].as_str().unwrap());
    let shared = call(&app, Request::builder().uri(uri), Body::empty()).await;
    assert_eq!(shared.status(), StatusCode::OK);
    let text = text_of(shared).await;
    assert!(text.contains("海"));
    for name in PRIVATE {
        assert!(!text.contains(name), "{text}");
    }
}
