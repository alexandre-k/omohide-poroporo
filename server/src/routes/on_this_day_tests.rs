//! "On this day": which photos count, and what reaches a fake LINE.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
};
use crate::{
    db,
    notify::line_messaging::LineMessagingNotifier,
    on_this_day::{self, Outcome},
    state::AppState,
};

#[derive(Default)]
struct FakeLine {
    used: i64,
    /// (retry key, recipients, text) of every message that was accepted.
    sent: Vec<(String, Vec<String>, String)>,
    /// Accepts the message, but the answer gets lost.
    lose_answer: bool,
    refuse: Option<StatusCode>,
}

type Line = Arc<Mutex<FakeLine>>;

async fn multicast(
    State(line): State<Line>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let mut line = line.lock().unwrap();
    if let Some(status) = line.refuse {
        return (status, Json(json!({ "message": "no" })));
    }
    let key = headers["x-line-retry-key"].to_str().unwrap().to_string();
    if line.sent.iter().any(|(k, _, _)| *k == key) {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "message": "accepted before" })),
        );
    }
    let to: Vec<String> = serde_json::from_value(body["to"].clone()).unwrap();
    let text = body["messages"][0]["text"].as_str().unwrap().to_string();
    line.used += to.len() as i64;
    line.sent.push((key, to, text));
    if line.lose_answer {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({})));
    }
    (StatusCode::OK, Json(json!({})))
}

async fn fake_line() -> (Line, LineMessagingNotifier) {
    let line = Line::default();
    let router = Router::new()
        .route("/v2/bot/message/multicast", post(multicast))
        .route(
            "/v2/bot/message/quota",
            get(|| async { Json(json!({ "type": "limited", "value": 200 })) }),
        )
        .route(
            "/v2/bot/message/quota/consumption",
            get(|State(line): State<Line>| async move {
                Json(json!({ "totalUsage": line.lock().unwrap().used }))
            }),
        )
        .with_state(line.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let client = LineMessagingNotifier::new("token".into(), http).with_base_url(&base);
    (line, client)
}

/// Hanako and Taro have joined with LINE.
async fn album() -> AppState {
    let state = test_state("http://unused", None).await;
    for (id, line_id) in [("hanako", "U-hanako"), ("taro", "U-taro")] {
        assert!(db::claim_member(&state.db, id, line_id, "").await.unwrap());
    }
    state
}

const POSTED: i64 = 1_798_500_000;

/// `taken` None: posted without a known date.
async fn post_photo(state: &AppState, id: &str, taken: Option<&str>, caption: &str) {
    let captured = match taken {
        Some(t) => t.parse::<DateTime<chrono::Utc>>().unwrap().timestamp(),
        None => POSTED,
    };
    let media_type = if id.starts_with("video") {
        "video"
    } else {
        "photo"
    };
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
         VALUES (?, 'hanako', ?, 't', ?, 'gdrive', ?, 'image/jpeg', ?, ?)",
    )
    .bind(id)
    .bind(media_type)
    .bind(caption)
    .bind(id)
    .bind(captured)
    .bind(POSTED)
    .execute(&state.db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO moment_people VALUES (?, 'sora')")
        .bind(id)
        .execute(&state.db)
        .await
        .unwrap();
}

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

async fn ids_on(state: &AppState, on: &str) -> Vec<String> {
    let moments = on_this_day::moments_on(&state.db, day(on)).await.unwrap();
    moments.into_iter().map(|m| m.id).collect()
}

#[tokio::test]
async fn only_real_dates_from_past_years_count_in_japanese_time() {
    let state = album().await;
    // 00:30 on the 29th and 23:30 on the 28th in Japan.
    post_photo(
        &state,
        "just-after-midnight",
        Some("2025-12-28T15:30:00Z"),
        "",
    )
    .await;
    post_photo(
        &state,
        "just-before-midnight",
        Some("2025-12-28T14:30:00Z"),
        "",
    )
    .await;
    post_photo(&state, "from-before-1970", Some("1965-12-29T03:00:00Z"), "").await;
    post_photo(&state, "this-year", Some("2026-12-29T03:00:00Z"), "").await;
    post_photo(&state, "other-day", Some("2025-11-29T03:00:00Z"), "").await;
    post_photo(&state, "no-known-date", None, "").await;
    post_photo(
        &state,
        "camera-clock-not-set",
        Some("1980-01-01T00:00:00Z"),
        "",
    )
    .await;
    post_photo(&state, "leap-day", Some("2024-02-29T03:00:00Z"), "").await;

    assert_eq!(
        ids_on(&state, "2026-12-29").await,
        ["from-before-1970", "just-after-midnight"]
    );
    // POSTED is December 29, 2026 in Japan.
    assert_eq!(
        ids_on(&state, "2027-12-29").await,
        ["from-before-1970", "just-after-midnight", "this-year"]
    );
    assert!(ids_on(&state, "2027-01-01").await.is_empty());
    assert_eq!(ids_on(&state, "2027-02-28").await, ["leap-day"]);
    assert!(ids_on(&state, "2028-02-28").await.is_empty());
    assert_eq!(ids_on(&state, "2028-02-29").await, ["leap-day"]);
}

#[tokio::test]
async fn the_message_names_the_years_and_links_to_the_day() {
    let state = album().await;
    let (line, client) = fake_line().await;
    post_photo(&state, "a", Some("2025-12-29T01:00:00Z"), "").await;
    post_photo(
        &state,
        "b",
        Some("2025-12-29T02:00:00Z"),
        "はじめての雪だるま",
    )
    .await;
    post_photo(&state, "video-c", Some("2025-12-29T03:00:00Z"), "").await;
    post_photo(&state, "d", Some("2023-12-29T03:00:00Z"), "").await;

    let outcome = on_this_day::run(&state, &client, day("2026-12-29")).await;
    assert_eq!(outcome.unwrap(), Outcome::Sent { people: 2 });

    let line = line.lock().unwrap();
    let (_, to, text) = &line.sent[0];
    assert_eq!(to, &["U-hanako", "U-taro"]);
    assert_eq!(
        text,
        "12月29日、あの日の思い出です。\n\n\
         1年前（2025年）の写真2枚と動画1本\n\
         そら「はじめての雪だるま」\n\n\
         3年前（2023年）の写真1枚\n\
         そら\n\n\
         アルバムで見る\n\
         https://album.test/?memories=2026-12-29"
    );
}

#[tokio::test]
async fn a_restart_or_a_lost_answer_never_sends_it_twice() {
    let state = album().await;
    let (line, client) = fake_line().await;
    post_photo(&state, "a", Some("2025-12-29T01:00:00Z"), "").await;
    let today = day("2026-12-29");

    line.lock().unwrap().lose_answer = true;
    assert!(on_this_day::run(&state, &client, today).await.is_err());
    // The quota is used up meanwhile; the message that is already out must still be settled.
    line.lock().unwrap().used = 200;
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::Sent { people: 2 }
    );
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::AlreadySent
    );
    assert_eq!(line.lock().unwrap().sent.len(), 1);
}

#[tokio::test]
async fn a_refused_message_is_tried_again_and_does_not_count() {
    let state = album().await;
    let (line, client) = fake_line().await;
    post_photo(&state, "a", Some("2025-12-29T01:00:00Z"), "").await;
    let today = day("2026-12-29");

    line.lock().unwrap().refuse = Some(StatusCode::TOO_MANY_REQUESTS);
    assert!(on_this_day::run(&state, &client, today).await.is_err());
    let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM on_this_day_messages")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(rows, 0);

    line.lock().unwrap().refuse = None;
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::Sent { people: 2 }
    );
}

#[tokio::test]
async fn nothing_goes_out_without_photos_or_when_new_photos_need_the_messages() {
    let state = album().await;
    let (line, client) = fake_line().await;
    let today = day("2026-12-29");
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::NoPhotos
    );
    post_photo(&state, "a", Some("2025-12-29T01:00:00Z"), "").await;
    line.lock().unwrap().used = 195;
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::KeptForNewPhotos
    );
    assert!(line.lock().unwrap().sent.is_empty());
}

#[tokio::test]
async fn each_person_can_turn_it_off_and_keep_the_other_messages() {
    let state = album().await;
    let (line, client) = fake_line().await;
    post_photo(&state, "a", Some("2025-12-29T01:00:00Z"), "").await;
    let cookie = session_cookie(&state, Some("taro"), "U-taro").await;
    let app = build_router(state.clone());

    let patch = |id: &str, body: Value| {
        let req = request("PATCH", &format!("/api/subscribers/{id}"), &cookie);
        call(&app, req, Body::from(body.to_string()))
    };
    let answer = json_of(patch("taro", json!({ "notify_memories": false })).await).await;
    assert_eq!(answer["notify_memories"], false);
    assert_eq!(answer["enabled"], true);
    assert_eq!(answer["notify_line"], true);

    let req = request("GET", "/api/subscribers", &cookie);
    let list = json_of(call(&app, req, Body::empty()).await).await;
    let memories: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap(), s["notify_memories"] == true))
        .collect();
    assert_eq!(memories, [("hanako", true), ("taro", false)]);

    let today = day("2026-12-29");
    assert_eq!(
        on_this_day::run(&state, &client, today).await.unwrap(),
        Outcome::Sent { people: 1 }
    );
    assert_eq!(line.lock().unwrap().sent[0].1, ["U-hanako"]);

    // Everything off covers this too.
    json_of(patch("hanako", json!({ "enabled": false })).await).await;
    post_photo(&state, "b", Some("2025-12-30T01:00:00Z"), "").await;
    assert_eq!(
        on_this_day::run(&state, &client, day("2026-12-30"))
            .await
            .unwrap(),
        Outcome::NobodyToTell
    );
}

#[tokio::test]
async fn the_album_shows_the_same_photos_to_the_family_only() {
    let state = album().await;
    post_photo(&state, "new", Some("2025-12-29T01:00:00Z"), "").await;
    post_photo(&state, "old", Some("2020-12-29T01:00:00Z"), "").await;
    let cookie = session_cookie(&state, Some("taro"), "U-taro").await;
    let app = build_router(state);

    let uri = "/api/on-this-day?day=2026-12-29";
    let body = json_of(call(&app, request("GET", uri, &cookie), Body::empty()).await).await;
    assert_eq!(body["day"], "2026-12-29");
    let years: Vec<_> = body["years"]
        .as_array()
        .unwrap()
        .iter()
        .map(|y| {
            (
                y["years_ago"].as_i64().unwrap(),
                y["moments"][0]["id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(years, [(1, "new"), (6, "old")]);

    let stranger = call(&app, request("GET", uri, ""), Body::empty()).await;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
}
