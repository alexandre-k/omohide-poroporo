//! Reading the album in parts: nothing is left out, whatever its age, and filters look at all of it.

use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
};
use crate::state::AppState;

pub struct Album {
    pub state: AppState,
    app: Router,
    cookie: String,
}

impl Album {
    pub async fn new() -> Self {
        Self::with_drive("http://unused").await
    }

    pub async fn with_drive(url: &str) -> Self {
        let state = test_state(url, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        let app = build_router(state.clone());
        Album { state, app, cookie }
    }

    pub async fn add(&self, id: &str, media_type: &str, person: &str, captured: i64, posted: i64) {
        sqlx::query(
            "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
             VALUES (?, 'hanako', ?, 't', 'c', 'gdrive', ?, 'image/jpeg', ?, ?)",
        )
        .bind(id)
        .bind(media_type)
        .bind(id)
        .bind(captured)
        .bind(posted)
        .execute(&self.state.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO moment_people VALUES (?, ?)")
            .bind(id)
            .bind(person)
            .execute(&self.state.db)
            .await
            .unwrap();
    }

    pub async fn get(&self, uri: &str) -> Value {
        json_of(call(&self.app, request("GET", uri, &self.cookie), Body::empty()).await).await
    }

    /// Follows the cursors to the end: the ids of every page.
    pub async fn pages(&self, uri: &str) -> Vec<Vec<String>> {
        let mut pages = vec![];
        let mut cursor = String::new();
        loop {
            let page = self.get(&format!("{uri}{cursor}")).await;
            pages.push(ids(&page));
            match page["next_cursor"].as_str() {
                Some(next) => cursor = format!("&cursor={next}"),
                None => return pages,
            }
        }
    }
}

pub fn ids(page: &Value) -> Vec<String> {
    let moments = page["moments"].as_array().unwrap();
    moments
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn every_photo_is_reached_once_even_in_a_batch_from_the_same_second() {
    let album = Album::new().await;
    for i in 0..250 {
        // 25 photos at a time share a second.
        let at = 1_000 + i / 25;
        album
            .add(&format!("m-{i:03}"), "photo", "sora", at, at)
            .await;
    }
    let newest_first: Vec<String> = (0..250).rev().map(|i| format!("m-{i:03}")).collect();

    for order in ["captured", "posted"] {
        let pages = album
            .pages(&format!("/api/moments?order={order}&limit=40"))
            .await;
        let sizes: Vec<_> = pages.iter().map(Vec::len).collect();
        assert_eq!(sizes, [40, 40, 40, 40, 40, 40, 10], "{order}");
        assert_eq!(pages.concat(), newest_first, "{order}");
    }

    let first = album.get("/api/moments").await;
    assert_eq!(ids(&first), newest_first[..30]);
    assert_eq!(first["total"], 250);
}

#[tokio::test]
async fn a_full_last_page_says_that_it_is_the_last() {
    let album = Album::new().await;
    for i in 0..4 {
        album.add(&format!("m-{i}"), "photo", "sora", i, i).await;
    }
    assert_eq!(
        album.pages("/api/moments?limit=2").await,
        [["m-3", "m-2"], ["m-1", "m-0"]]
    );
}

#[tokio::test]
async fn a_filter_finds_the_old_photos_behind_many_newer_ones() {
    let album = Album::new().await;
    album.add("sora-old", "photo", "sora", 10, 10).await;
    album.add("taro-video", "video", "taro", 11, 11).await;
    for i in 0..120 {
        album
            .add(&format!("m-{i}"), "photo", "hanako", 100 + i, 100 + i)
            .await;
    }

    let sora = album.get("/api/moments?person=sora").await;
    assert_eq!(ids(&sora), ["sora-old"]);
    assert_eq!(sora["total"], 1);
    assert_eq!(sora["next_cursor"], Value::Null);
    let both = album.get("/api/moments?person=sora,taro").await;
    assert_eq!(ids(&both), ["taro-video", "sora-old"]);
    let videos = album.get("/api/moments?type=video").await;
    assert_eq!(ids(&videos), ["taro-video"]);
    let none = album.get("/api/moments?person=sora&type=video").await;
    assert_eq!((ids(&none).len(), &none["total"]), (0, &json!(0)));

    // One person's album goes on past its first page too.
    let pages = album.pages("/api/albums/hanako?limit=50").await;
    let sizes: Vec<_> = pages.iter().map(Vec::len).collect();
    assert_eq!(sizes, [50, 50, 20]);
}

#[tokio::test]
async fn a_moment_with_two_of_the_chosen_people_is_listed_once() {
    let album = Album::new().await;
    album.add("m-1", "photo", "sora", 1, 1).await;
    sqlx::raw_sql("INSERT INTO moment_people VALUES ('m-1', 'taro')")
        .execute(&album.state.db)
        .await
        .unwrap();
    let page = album.get("/api/moments?person=sora,taro").await;
    assert_eq!(ids(&page), ["m-1"]);
    assert_eq!(page["total"], 1);
    assert_eq!(page["moments"][0]["people"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn old_photos_posted_today_go_by_their_date_or_come_first_as_asked() {
    let album = Album::new().await;
    album.add("last-week", "photo", "sora", 900, 900).await;
    // Before 1970, as a scanned print can be.
    album.add("scan", "photo", "sora", -500, 1_000).await;
    album.add("childhood", "photo", "sora", 200, 1_001).await;

    for (order, expected) in [
        ("captured", ["last-week", "childhood", "scan"]),
        ("posted", ["childhood", "scan", "last-week"]),
    ] {
        let uri = format!("/api/moments?limit=1&order={order}");
        assert_eq!(album.pages(&uri).await.concat(), expected);
    }
    assert_eq!(
        ids(&album.get("/api/moments").await),
        ["last-week", "childhood", "scan"]
    );
}

#[tokio::test]
async fn posts_added_or_deleted_while_scrolling_do_not_shift_the_next_page() {
    let album = Album::new().await;
    for i in 0..6 {
        album.add(&format!("m-{i}"), "photo", "sora", i, i).await;
    }
    let first = album.get("/api/moments?limit=3").await;
    assert_eq!(ids(&first), ["m-5", "m-4", "m-3"]);

    album.add("m-new", "photo", "sora", 9, 9).await;
    // The very post the next page starts after.
    sqlx::raw_sql("DELETE FROM moments WHERE id = 'm-3'")
        .execute(&album.state.db)
        .await
        .unwrap();
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = album
        .get(&format!("/api/moments?limit=3&cursor={cursor}"))
        .await;
    assert_eq!(ids(&second), ["m-2", "m-1", "m-0"]);
}

#[tokio::test]
async fn one_post_can_be_opened_by_its_id() {
    let album = Album::new().await;
    album.add("m-1", "photo", "sora", 1, 2).await;
    let moment = album.get("/api/moments/m-1").await;
    assert_eq!(
        (&moment["id"], &moment["people"]),
        (&json!("m-1"), &json!(["sora"]))
    );

    let gone = request("GET", "/api/moments/m-gone", &album.cookie);
    let gone = call(&album.app, gone, Body::empty()).await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    let stranger = call(
        &album.app,
        request("GET", "/api/moments/m-1", ""),
        Body::empty(),
    )
    .await;
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_broken_cursor_is_refused() {
    let album = Album::new().await;
    for cursor in ["x", "1", "1.x", "1.2.3"] {
        let uri = format!("/api/moments?cursor={cursor}");
        let req = request("GET", &uri, &album.cookie).header(header::ACCEPT, "*/*");
        let res = call(&album.app, req, Body::empty()).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{cursor}");
        assert!(text_of(res).await.contains("cursor"));
    }
}

#[tokio::test]
async fn an_album_cover_is_the_latest_photo_of_the_person_however_old() {
    let album = Album::new().await;
    album.add("sora-1", "photo", "sora", 1, 5).await;
    album.add("sora-2", "photo", "sora", 2, 4).await;
    for i in 0..40 {
        album
            .add(&format!("m-{i}"), "photo", "hanako", 100 + i, 100 + i)
            .await;
    }
    let family = album.get("/api/family").await;
    let covers: Vec<_> = family["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["cover_image"].as_str().unwrap())
        .collect();
    assert_eq!(
        covers,
        [
            "https://album.test/api/media/m-39?variant=thumb",
            "",
            "https://album.test/api/media/sora-2?variant=thumb",
        ]
    );
}

#[tokio::test]
async fn from_a_day_in_the_middle_the_album_goes_on_in_both_directions() {
    let album = Album::new().await;
    for i in 0..10 {
        album
            .add(&format!("m-{i}"), "photo", "sora", 100 + i / 2, 1)
            .await;
    }
    // Everything before second 103: m-5 and older.
    let page = album.get("/api/moments?limit=2&before=103").await;
    assert_eq!(ids(&page), ["m-5", "m-4"]);
    assert_eq!((&page["total"], &page["newer"]), (&json!(10), &json!(4)));
    let older = page["next_cursor"].as_str().unwrap();
    let older = album
        .get(&format!("/api/moments?limit=9&cursor={older}"))
        .await;
    assert_eq!(ids(&older), ["m-3", "m-2", "m-1", "m-0"]);

    // Upwards the pages are newest first too, and the nearest ones come first.
    let up = |cursor: &Value| {
        let cursor = cursor.as_str().unwrap();
        format!("/api/moments?limit=3&direction=newer&cursor={cursor}")
    };
    let newer = album.get(&up(&page["newer_cursor"])).await;
    assert_eq!(ids(&newer), ["m-8", "m-7", "m-6"]);
    let newest = album.get(&up(&newer["newer_cursor"])).await;
    assert_eq!(ids(&newest), ["m-9"]);
    assert_eq!(newest["newer_cursor"], Value::Null);

    // From the top there is nothing newer.
    let top = album.get("/api/moments?limit=2").await;
    assert_eq!(
        (&top["newer"], &top["newer_cursor"]),
        (&json!(0), &Value::Null)
    );
}

#[tokio::test]
async fn a_day_before_the_first_photo_still_leads_to_the_ones_after_it() {
    let album = Album::new().await;
    album.add("m-1", "photo", "sora", 100, 1).await;
    album.add("m-2", "photo", "sora", 200, 1).await;
    let page = album.get("/api/moments?before=50").await;
    assert_eq!(ids(&page).len(), 0);
    assert_eq!(page["newer"], 2);
    let cursor = page["newer_cursor"].as_str().unwrap();
    let uri = format!("/api/moments?limit=1&direction=newer&cursor={cursor}");
    assert_eq!(ids(&album.get(&uri).await), ["m-1"]);
}
