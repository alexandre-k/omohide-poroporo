//! What a share link gives to the family, and to nobody else.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{StatusCode, header},
    response::Response,
};
use chrono::Utc;
use serde_json::{Value, json};

use crate::{config::Config, link_ends, state::AppState, without_metadata::video::sample::film};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Drive, start_fake_drive},
};

struct Album {
    app: Router,
    state: AppState,
    drive: Drive,
    cookie: String,
    /// In the family, too: who opens the links.
    visitor: String,
}

async fn album() -> Album {
    let (base, drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let visitor = session_cookie(&state, Some("taro"), "U-taro").await;
    Album {
        app: build_router(state.clone()),
        state,
        drive,
        cookie,
        visitor,
    }
}

impl Album {
    fn file(&self, content: &[u8]) -> String {
        let mut drive = self.drive.lock();
        let id = drive.add("file", "image/jpeg", "root");
        drive.nodes.get_mut(&id).unwrap().content = content.to_vec().into();
        id
    }

    async fn post(&self, id: &str, kind: &str, person: &str, file: &[u8], preview: Option<&[u8]>) {
        let file = self.file(file);
        let preview = preview.map(|p| self.file(p));
        sqlx::query(
            "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend,
                object_key, thumb_object_key, mime_type, captured_at, created_at)
             VALUES (?, 'hanako', ?, 'たろうと海', 'たろうと海', 'gdrive', ?, ?, 'x/y', 1, 1)",
        )
        .bind(id)
        .bind(kind)
        .bind(file)
        .bind(preview)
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

    async fn share(&self, scope: &str, targets: &[&str]) -> Value {
        let body = json!({ "scope": scope, "target_ids": targets }).to_string();
        let req = request("POST", "/api/shares", &self.cookie);
        json_of(call(&self.app, req, Body::from(body)).await).await
    }

    async fn visit(&self, uri: &str) -> Response {
        call(&self.app, request("GET", uri, &self.visitor), Body::empty()).await
    }

    async fn open(&self, link: &Value) -> Response {
        let token = link["token"].as_str().unwrap();
        self.visit(&format!("/api/s/{token}")).await
    }

    async fn urls(&self, link: &Value, which: &str) -> Vec<String> {
        let shared = json_of(self.open(link).await).await;
        let urls = shared["moments"].as_array().unwrap().iter();
        urls.map(|m| m[which].as_str().unwrap().replace("https://album.test", ""))
            .collect()
    }
}

async fn bytes_of(res: Response) -> Vec<u8> {
    to_bytes(res.into_body(), usize::MAX).await.unwrap().into()
}

fn jpeg(picture: &str) -> Vec<u8> {
    let exif = b"\xFF\xE1\0\x0EExif\0\0SECRET";
    let scan = b"\xFF\xDA\0\x02";
    [
        &b"\xFF\xD8"[..],
        exif,
        scan,
        picture.as_bytes(),
        b"\xFF\xD9",
    ]
    .concat()
}

fn clean_jpeg(picture: &str) -> Vec<u8> {
    [
        &b"\xFF\xD8\xFF\xDA\0\x02"[..],
        picture.as_bytes(),
        b"\xFF\xD9",
    ]
    .concat()
}

#[tokio::test]
async fn a_link_tells_nothing_but_the_photos() {
    let a = album().await;
    a.post("m-1", "photo", "taro", b"", None).await;
    let link = a.share("moment", &["m-1"]).await;
    let shared = json_of(a.open(&link).await).await;

    let token = link["token"].as_str().unwrap();
    assert_eq!(link["url"], format!("https://album.test/?share={token}"));
    let media = format!("https://album.test/api/media/m-1?share={token}");
    assert_eq!(
        shared,
        json!({
            "expires_at": link["expires_at"],
            "moments": [{
                "type": "photo", "media_url": media, "image_url": format!("{media}&variant=thumb"),
            }],
        })
    );
}

#[tokio::test]
async fn a_link_opens_only_what_it_was_made_for() {
    let a = album().await;
    for (id, person) in [("m-1", "taro"), ("m-2", "taro"), ("m-3", "sora")] {
        a.post(id, "photo", person, &jpeg(id), None).await;
    }
    let one = a.share("moment", &["m-1"]).await;
    let some = a.share("bundle", &["m-3", "m-1"]).await;
    let all_of_taro = a.share("album", &["taro"]).await;
    // Deleted since it was shared.
    let gone = a.share("moment", &["m-0"]).await;
    // Added since the album was shared.
    a.post("m-4", "photo", "taro", &jpeg("m-4"), None).await;

    let stranger = session_cookie(&a.state, None, "U-stranger").await;

    for (link, expected) in [
        (&one, vec!["m-1"]),
        (&some, vec!["m-3", "m-1"]),
        (&all_of_taro, vec!["m-1", "m-2", "m-4"]),
        (&gone, vec![]),
    ] {
        let mut shown = Vec::new();
        for uri in a.urls(link, "media_url").await {
            shown.push(bytes_of(a.visit(&uri).await).await);
        }
        let mut pictures: Vec<_> = expected.iter().map(|id| clean_jpeg(id)).collect();
        if link == &all_of_taro {
            shown.sort();
            pictures.sort();
        }
        assert_eq!(shown, pictures);

        let token = link["token"].as_str().unwrap();
        for id in ["m-0", "m-1", "m-2", "m-3", "m-4"] {
            let res = a.visit(&format!("/api/media/{id}?share={token}")).await;
            assert_eq!(res.status() == StatusCode::OK, expected.contains(&id));
        }
        // Nor is it a way into the album without having joined.
        for uri in ["/api/moments", "/api/family", "/api/media/m-1"] {
            let uri = format!("{uri}?share={token}&token={token}");
            let res = call(&a.app, request("GET", &uri, &stranger), Body::empty()).await;
            assert!(!res.status().is_success(), "{uri}");
        }
    }
}

#[tokio::test]
async fn a_link_says_in_japanese_why_it_ended() {
    let a = album().await;
    a.post("m-1", "photo", "taro", &jpeg("m-1"), None).await;
    let link = a.share("moment", &["m-1"]).await;
    let token = link["token"].as_str().unwrap();
    let media = a.urls(&link, "media_url").await.remove(0);

    let set = |change: &'static str| {
        let sql = format!("UPDATE share_links SET {change}");
        let db = a.state.db.clone();
        async move { sqlx::raw_sql(&sql).execute(&db).await.unwrap() }
    };
    let ended = |message: &'static str| {
        let uris = [format!("/api/s/{token}"), media.clone()];
        let a = &a;
        async move {
            for uri in uris {
                let res = a.visit(&uri).await;
                assert_eq!(res.status(), StatusCode::GONE);
                assert!(text_of(res).await.contains(message));
            }
        }
    };
    for end in ["expires_at = unixepoch() - 1", "expires_at = unixepoch()"] {
        set(end).await;
        ended("このリンクの期限が切れました。").await;
    }
    set("expires_at = unixepoch() + 60, revoked_at = 1").await;
    ended("このリンクの共有は終わりました。").await;

    let unknown = a.visit("/api/s/unknown").await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    assert!(
        text_of(unknown)
            .await
            .contains("このリンクは期限が切れたか、削除されています。")
    );
}

#[tokio::test]
async fn a_link_lives_as_long_as_the_setting_says_and_no_longer() {
    const DAY: i64 = 86_400;
    let mut a = album().await;
    a.post("m-1", "photo", "taro", &jpeg("m-1"), None).await;
    for (max_days, asked, days) in [
        (1, json!(null), 1),
        (1, json!(365), 1),
        (1, json!(-5), 1),
        (7, json!(null), 7),
        (7, json!(2), 2),
        (7, json!(8), 7),
    ] {
        let config = Config {
            share_link_max_days: max_days,
            ..(*a.state.config).clone()
        };
        a.state.config = config.into();
        a.app = build_router(a.state.clone());
        let body = json!({ "scope": "moment", "target_ids": ["m-1"], "expires_days": asked });
        let req = request("POST", "/api/shares", &a.cookie);
        let before = Utc::now().timestamp();
        let link = json_of(call(&a.app, req, Body::from(body.to_string())).await).await;
        let made_at = link["expires_at"].as_i64().unwrap() - days * DAY;
        assert!(
            (before..=Utc::now().timestamp()).contains(&made_at),
            "{max_days} {asked}"
        );
    }
}

#[tokio::test]
async fn ended_links_are_deleted_and_nothing_else_is() {
    let a = album().await;
    a.post("m-1", "photo", "taro", &jpeg("m-1"), None).await;
    let link = a.share("moment", &["m-1"]).await;
    let url = format!("/api/s/{}", link["token"].as_str().unwrap());
    // From the time when links lived until the 30th day, or without an end.
    sqlx::raw_sql(
        "INSERT INTO share_links
            (token, scope, target_ids_json, created_by, created_at, expires_at, revoked_at)
         SELECT token, 'album', '[\"taro\"]', 'hanako', unixepoch() - age, unixepoch() + ends, revoked
         FROM (SELECT 'old' AS token, 86400 AS age, 2500000 AS ends, NULL AS revoked
               UNION ALL SELECT 'old-revoked', 90000, 2500000, 1
               UNION ALL SELECT 'old-endless', 90000, NULL, NULL
               UNION ALL SELECT 'young', 3600, 2500000, NULL
               UNION ALL SELECT 'young-revoked', 3600, 2500000, 1
               UNION ALL SELECT 'short', 3600, 60, NULL)",
    )
    .execute(&a.state.db)
    .await
    .unwrap();
    let links = || async {
        sqlx::query_as::<_, (String, i64)>(
            "SELECT token, (expires_at - created_at + 30) / 60 FROM share_links
             WHERE token NOT IN (SELECT token FROM share_links WHERE scope = 'moment')
             ORDER BY token",
        )
        .fetch_all(&a.state.db)
        .await
        .unwrap()
    };
    let link = |token: &str, minutes| (token.to_string(), minutes);

    link_ends::at_start(&a.state.db, 1).await.unwrap();
    let kept = [
        link("short", 61),
        link("young", 24 * 60),
        link("young-revoked", 24 * 60),
    ];
    assert_eq!(links().await, kept);
    // A longer period later on does not bring any of them more time.
    link_ends::at_start(&a.state.db, 30).await.unwrap();
    assert_eq!(links().await, kept);

    // What the task does while the server runs.
    sqlx::raw_sql("UPDATE share_links SET expires_at = unixepoch() WHERE token = 'young'")
        .execute(&a.state.db)
        .await
        .unwrap();
    assert_eq!(link_ends::delete_ended(&a.state.db).await.unwrap(), 1);
    assert_eq!(links().await, [kept[0].clone(), kept[2].clone()]);
    assert_eq!(
        a.visit("/api/s/young").await.status(),
        StatusCode::NOT_FOUND
    );

    assert_eq!(a.visit(&url).await.status(), StatusCode::OK);
    assert_eq!(bytes_of(a.visit("/api/media/m-1").await).await, jpeg("m-1"));
}

#[tokio::test]
async fn photos_lose_where_they_were_taken() {
    let a = album().await;
    let heic = b"\0\0\0\x18ftypheic SECRET";
    a.post("m-1", "photo", "taro", &jpeg("whole"), Some(&jpeg("small")))
        .await;
    a.post("m-2", "photo", "taro", heic, Some(&jpeg("small")))
        .await;
    a.post("m-3", "photo", "taro", heic, None).await;
    let link = a.share("bundle", &["m-1", "m-2", "m-3"]).await;

    let whole = a.urls(&link, "media_url").await;
    let small = a.urls(&link, "image_url").await;
    for (uri, picture) in [
        (&whole[0], Some("whole")),
        (&small[0], Some("small")),
        (&whole[1], Some("small")),
        (&small[1], Some("small")),
        (&whole[2], None),
        (&small[2], None),
    ] {
        let res = a.visit(uri).await;
        let Some(picture) = picture else {
            assert_eq!(res.status(), StatusCode::NOT_FOUND);
            continue;
        };
        assert_eq!(res.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(res.headers()["x-robots-tag"], "noindex, nofollow");
        let clean = clean_jpeg(picture);
        assert_eq!(
            res.headers()[header::CONTENT_LENGTH],
            clean.len().to_string()
        );
        assert_eq!(bytes_of(res).await, clean);
    }
    // The family still gets the original.
    let own = call(
        &a.app,
        request("GET", "/api/media/m-1", &a.cookie),
        Body::empty(),
    )
    .await;
    assert_eq!(bytes_of(own).await, jpeg("whole"));
}

#[tokio::test]
async fn videos_lose_where_they_were_taken_and_can_still_be_wound() {
    let a = album().await;
    let film = film();
    a.post("m-1", "video", "taro", &film, None).await;
    a.post(
        "m-2",
        "video",
        "taro",
        b"\x1A\x45\xDF\xA3 webm SECRET",
        None,
    )
    .await;
    let link = a.share("bundle", &["m-1", "m-2"]).await;
    let uris = a.urls(&link, "media_url").await;

    let whole = bytes_of(a.visit(&uris[0]).await).await;
    assert_eq!(whole.len(), film.len());
    let text = String::from_utf8_lossy(&whole);
    assert!(
        text.contains("PICTURE1") && !text.contains("SECRET"),
        "{text}"
    );

    let total = film.len();
    for (range, start, end) in [
        ("bytes=0-1".to_string(), 0, 2),
        ("bytes=30-59".to_string(), 30, 60),
        (format!("bytes={}-", total - 25), total - 25, total),
    ] {
        let req = request("GET", &uris[0], &a.visitor).header(header::RANGE, &range);
        let res = call(&a.app, req, Body::empty()).await;
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            res.headers()[header::CONTENT_RANGE],
            format!("bytes {start}-{}/{total}", end - 1)
        );
        assert_eq!(bytes_of(res).await, whole[start..end], "{range}");
    }

    assert_eq!(a.visit(&uris[1]).await.status(), StatusCode::NOT_FOUND);
    // No preview: the film itself is not sent in its place.
    let preview = a.urls(&link, "image_url").await.remove(0);
    assert_eq!(a.visit(&preview).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_failing_drive_tells_a_visitor_no_details() {
    let a = album().await;
    a.post("m-1", "photo", "taro", &jpeg("m-1"), None).await;
    let link = a.share("moment", &["m-1"]).await;
    let uri = a.urls(&link, "media_url").await.remove(0);
    a.drive.lock().nodes.clear();
    let res = a.visit(&uri).await;
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(text_of(res).await, r#"{"error":"Internal server error"}"#);
}

#[tokio::test]
async fn a_link_opens_only_for_people_who_joined() {
    let a = album().await;
    a.post("m-1", "photo", "taro", &jpeg("m-1"), None).await;
    let link = a.share("moment", &["m-1"]).await;
    let page = format!("/api/s/{}", link["token"].as_str().unwrap());
    let media = a.urls(&link, "media_url").await.remove(0);
    let small = a.urls(&link, "image_url").await.remove(0);
    let stranger = session_cookie(&a.state, None, "U-stranger").await;
    let open = |uri: String, cookie: String| {
        let app = a.app.clone();
        async move { call(&app, request("GET", &uri, &cookie), Body::empty()).await }
    };

    for uri in [&page, &media, &small] {
        for cookie in ["", "omohide_session=made-up"] {
            let res = open(uri.clone(), cookie.into()).await;
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{uri}");
            let text = text_of(res).await;
            assert_eq!(text, r#"{"error":"LINEでログインしてください。"}"#);
        }
        // Logged in with LINE, but never joined with the invite code.
        let res = open(uri.clone(), stranger.clone()).await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{uri}");
        assert!(!text_of(res).await.contains("m-1"));
        for cookie in [&a.visitor, &a.cookie] {
            let res = open(uri.clone(), cookie.clone()).await;
            assert_eq!(res.status(), StatusCode::OK, "{uri}");
        }
    }

    // Nobody has to log in just to read that the link has ended.
    sqlx::raw_sql("UPDATE share_links SET revoked_at = 1")
        .execute(&a.state.db)
        .await
        .unwrap();
    let res = open(page, String::new()).await;
    assert_eq!(res.status(), StatusCode::GONE);
}

#[tokio::test]
async fn a_login_from_a_link_goes_back_to_it() {
    let a = album().await;
    let get = |uri: String, cookie: String| {
        let app = a.app.clone();
        async move { call(&app, request("GET", &uri, &cookie), Body::empty()).await }
    };
    for (start, back) in [
        (
            "?share=a-b_c",
            "https://album.test/?share=a-b_c&auth_error=no",
        ),
        // Whatever stands there stays one value of our own address.
        (
            "?share=x%26y%3D%2F%2Fevil.test",
            "https://album.test/?share=x%26y%3D%2F%2Fevil.test&auth_error=no",
        ),
        ("", "https://album.test/?auth_error=no"),
    ] {
        let res = get(format!("/api/auth/line/start{start}"), String::new()).await;
        let to_line = res.headers()[header::LOCATION].to_str().unwrap();
        assert!(
            !to_line.contains("a-b_c"),
            "LINE learns the link: {to_line}"
        );
        let state = to_line.split("&state=").nth(1).unwrap();
        let state = state.split('&').next().unwrap();
        let cookie = res.headers()[header::SET_COOKIE].to_str().unwrap();
        let cookie = cookie.split(';').next().unwrap().to_string();

        let uri = format!("/api/auth/line/callback?error=no&state={state}");
        let res = get(uri, cookie).await;
        assert_eq!(res.headers()[header::LOCATION], back);
    }
}
