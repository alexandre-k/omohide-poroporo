//! Who gets to see the family's names, and joining as one of them.

use axum::{body::Body, http::StatusCode};
use serde_json::json;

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
    let owners: Vec<_> = family["members"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["is_owner"] == true)
        .map(|m| m["short_name"].as_str().unwrap())
        .collect();
    assert_eq!(owners, ["はなこ"]);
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
async fn the_short_name_stands_in_for_a_full_name_nobody_gave() {
    let state = test_state("http://unused", None).await;
    sqlx::query("UPDATE members SET full_name = '' WHERE id = 'taro'")
        .execute(&state.db)
        .await
        .unwrap();
    let me = session_cookie(&state, Some("taro"), "U-me").await;
    let new = session_cookie(&state, None, "U-new").await;
    let app = build_router(state);

    let options = request("POST", "/api/auth/join/options", &new);
    let options = json_of(call(&app, options, code_body(INVITE_CODE)).await).await;
    let mut names = vec![options["members"][1]["full_name"].clone()];
    let profile = request("GET", "/api/auth/me", &me);
    names.push(
        json_of(call(&app, profile, Body::empty()).await).await["member"]["full_name"].clone(),
    );
    let family = request("GET", "/api/family", &me);
    names.push(
        json_of(call(&app, family, Body::empty()).await).await["members"][1]["full_name"].clone(),
    );
    assert_eq!(names, ["たろう", "たろう", "たろう"]);
}
