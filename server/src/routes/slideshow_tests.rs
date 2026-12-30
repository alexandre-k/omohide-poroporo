//! The list behind the digital photo frame.

use axum::{body::Body, http::StatusCode};
use serde_json::json;

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
};
use crate::state::AppState;

async fn add(state: &AppState, id: &str, media_type: &str, captured_at: i64, people: &[&str]) {
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, duration_sec, title, caption, storage_backend, object_key, thumb_object_key, mime_type, captured_at, created_at)
         VALUES (?, 'hanako', ?, ?, '', ?, 'gdrive', ?, ?, 'x/y', ?, 1800000000)",
    )
    .bind(id)
    .bind(media_type)
    .bind((media_type == "video").then_some(12))
    .bind(format!("caption {id}"))
    .bind(id)
    .bind((media_type == "video").then_some("thumb"))
    .bind(captured_at)
    .execute(&state.db)
    .await
    .unwrap();
    for person in people {
        sqlx::query("INSERT INTO moment_people (moment_id, member_id) VALUES (?, ?)")
            .bind(id)
            .bind(person)
            .execute(&state.db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn lists_everything_oldest_first_with_the_day_in_japan() {
    let state = test_state("http://unused", None).await;
    // 2025-12-31 15:00 UTC is already New Year's Day in Japan.
    add(
        &state,
        "new-year",
        "video",
        1_767_193_200,
        &["sora", "taro"],
    )
    .await;
    add(&state, "new-years-eve", "photo", 1_767_193_199, &["sora"]).await;
    sqlx::query("UPDATE members SET retired = 1 WHERE id = 'taro'")
        .execute(&state.db)
        .await
        .unwrap();
    let cookie = session_cookie(&state, Some("hanako"), "U-hanako").await;
    let app = build_router(state);

    let res = call(
        &app,
        request("GET", "/api/slideshow", &cookie),
        Body::empty(),
    )
    .await;
    assert_eq!(
        json_of(res).await,
        json!([
            {
                "id": "new-years-eve", "author_name": "はなこ", "author_avatar": "",
                "type": "photo", "duration_sec": null,
                "caption": "caption new-years-eve", "day": "2025-12-31", "time": "23:59", "day_known": true,
                "people": ["sora"], "has_thumb": false, "has_screen": false,
            },
            {
                "id": "new-year", "author_name": "はなこ", "author_avatar": "",
                "type": "video", "duration_sec": 12,
                "caption": "caption new-year", "day": "2026-01-01", "time": "00:00", "day_known": true,
                "people": ["sora"], "has_thumb": true, "has_screen": false,
            },
        ])
    );
}

#[tokio::test]
async fn says_when_the_day_is_only_a_guess() {
    let state = test_state("http://unused", None).await;
    add(&state, "taken", "photo", 1_700_000_000, &[]).await;
    add(&state, "from-the-file", "photo", 1_700_000_001, &[]).await;
    sqlx::query("UPDATE moments SET date_is_guess = 1 WHERE id = 'from-the-file'")
        .execute(&state.db)
        .await
        .unwrap();
    // The time it was posted, for want of anything better.
    add(&state, "posted", "photo", 1_800_000_000, &[]).await;
    let cookie = session_cookie(&state, Some("hanako"), "U-hanako").await;
    let app = build_router(state);

    let res = call(
        &app,
        request("GET", "/api/slideshow", &cookie),
        Body::empty(),
    )
    .await;
    let items = json_of(res).await;
    let known: Vec<_> = items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["day_known"])
        .collect();
    assert_eq!(known, [true, false, false]);
}

#[tokio::test]
async fn is_only_for_the_family() {
    let state = test_state("http://unused", None).await;
    let stranger = session_cookie(&state, None, "U-stranger").await;
    let app = build_router(state);
    for cookie in ["", stranger.as_str()] {
        let res = call(
            &app,
            request("GET", "/api/slideshow", cookie),
            Body::empty(),
        )
        .await;
        assert!(
            matches!(
                res.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ),
            "{}",
            res.status()
        );
    }
}
