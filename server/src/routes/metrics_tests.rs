//! The metrics: what they count, that nothing private is in them, and where they can be read.
//!
//! All tests of the server count into the same figures, so these look for "at least".

use axum::{
    body::{Body, to_bytes},
    http::{StatusCode, header},
};
use serde_json::json;

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::start_fake_drive,
};
use crate::metrics::{self, METRICS};

/// The value of the line that starts like this. None: there is no such line.
fn value(text: &str, line: &str) -> Option<f64> {
    let rest = text.lines().find_map(|l| l.strip_prefix(line))?;
    rest.trim().parse().ok()
}

fn now(line: &str) -> f64 {
    value(&METRICS.text().unwrap(), line).unwrap_or(0.0)
}

#[tokio::test]
async fn the_album_never_shows_them_at_its_own_address() {
    let page = std::env::temp_dir().join(format!("omohide-page-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&page).unwrap();
    std::fs::write(page.join("index.html"), "the page").unwrap();
    for dir in [None, page.to_str()] {
        let state = test_state("http://127.0.0.1:1", dir).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        let app = build_router(state);
        for uri in ["/metrics", "/metrics/", "/api/metrics", "//metrics"] {
            let res = call(&app, request("GET", uri, &cookie), Body::empty()).await;
            assert_eq!(res.status(), StatusCode::NOT_FOUND, "{uri}");
            assert!(!text_of(res).await.contains("omohide_"));
        }
    }
}

#[tokio::test]
async fn their_own_address_shows_nothing_else() {
    let app = metrics::router(&METRICS);
    let get = |uri: &str| call(&app, request("GET", uri, ""), Body::empty());
    let res = get("/metrics").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_TYPE],
        "text/plain; version=0.0.4"
    );
    assert!(text_of(res).await.contains("omohide_uploads_total"));
    for uri in ["/", "/healthz", "/api/family", "/api/moments"] {
        assert_eq!(get(uri).await.status(), StatusCode::NOT_FOUND, "{uri}");
    }
    let res = call(&app, request("POST", "/metrics", ""), Body::empty()).await;
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn a_post_is_counted_from_the_phone_to_the_screen() {
    let (base, _drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);
    let started = r#"omohide_uploads_total{media="photo",stage="started"}"#;
    let posted = r#"omohide_uploads_total{media="photo",stage="posted"}"#;
    let sent = r#"omohide_media_bytes_total{via="server"}"#;
    let google = r#"omohide_calls_total{remote="google",result="ok"}"#;
    let init_route =
        r#"omohide_http_requests_total{method="POST",route="/api/uploads/init",status="2xx"}"#;
    let lines = [started, posted, sent, google, init_route];
    let before = lines.map(now);

    let photo = vec![7u8; 100_000];
    let init = json!({ "mime_type": "image/jpeg", "media_type": "photo" });
    let req = request("POST", "/api/uploads/init", &cookie);
    let init = json_of(call(&app, req, Body::from(init.to_string())).await).await;
    let put = request(
        "PUT",
        init["media"]["upload_url"].as_str().unwrap(),
        &cookie,
    )
    .header(header::CONTENT_LENGTH, photo.len());
    json_of(call(&app, put, Body::from(photo.clone())).await).await;
    let commit = json!({
        "upload_id": init["upload_id"], "people": ["sora"], "caption": "",
        "notify_subscribers": false,
    });
    let req = request("POST", "/api/moments", &cookie);
    let moment = json_of(call(&app, req, Body::from(commit.to_string())).await).await;
    let media = format!("/api/media/{}", moment["id"].as_str().unwrap());
    let res = call(&app, request("GET", &media, &cookie), Body::empty()).await;
    assert_eq!(res.headers()[header::CONTENT_LENGTH], "100000");
    assert_eq!(to_bytes(res.into_body(), usize::MAX).await.unwrap(), photo);

    let added: Vec<f64> = lines.iter().zip(before).map(|(l, b)| now(l) - b).collect();
    for (line, (added, least)) in lines
        .iter()
        .zip(added.iter().zip([1.0, 1.0, 100_000.0, 3.0, 1.0]))
    {
        assert!(*added >= least, "{line}: {added}");
    }
}

#[tokio::test]
async fn nothing_private_and_nothing_made_up_by_a_visitor_is_in_them() {
    let (base, _drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U-himitsu").await;
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend,
                              object_key, mime_type, captured_at, created_at, place)
         VALUES ('m-himitsu', 'hanako', 'photo', '海', '海の写真', 'gdrive', 'drive-himitsu',
                 'image/jpeg', 1, 1, '京都府 京都市左京区')",
    )
    .execute(&state.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO problems (area, problem, since, seen_at, raised_at, retry_key)
         VALUES ('disk', 'disk', 1, 1, 1, 'key-himitsu')",
    )
    .execute(&state.db)
    .await
    .unwrap();
    let app = build_router(state.clone());
    for (method, uri) in [
        ("GET", "/api/moments/m-himitsu"),
        ("GET", "/api/media/m-himitsu?variant=himitsu"),
        ("GET", "/api/media/m-himitsu/direct"),
        ("GET", "/api/s/token-himitsu"),
        ("GET", "/api/albums/hanako"),
        ("GET", "/api/moments?text=himitsu"),
        ("GET", "/himitsu/../himitsu.php"),
        ("HIMITSU", "/api/moments"),
        ("DELETE", "/api/shares/token-himitsu"),
        ("GET", "/healthz"),
    ] {
        let res = call(&app, request(method, uri, &cookie), Body::empty()).await;
        to_bytes(res.into_body(), usize::MAX).await.unwrap();
    }
    metrics::refresh(&state).await.unwrap();

    let text = METRICS.text().unwrap();
    assert!(text.is_ascii(), "a name or a caption");
    for word in [
        "himitsu",
        "HIMITSU",
        "hanako",
        "healthz",
        "127.0.0.1",
        "omohide-",
        "album.test",
    ] {
        assert!(!text.contains(word), "{word}");
    }
    let requests = |method: &str, route: &str| {
        let line = format!(
            r#"omohide_http_request_duration_seconds_count{{method="{method}",route="{route}"}}"#
        );
        value(&text, &line).unwrap_or(0.0)
    };
    for route in [
        "/api/moments/{id}",
        "/api/media/{id}",
        "/api/s/{token}",
        "other",
    ] {
        assert!(requests("GET", route) >= 1.0, "{route}");
    }
    assert!(requests("OTHER", "/api/moments") >= 1.0);
    let no_error =
        r#"omohide_http_requests_total{method="GET",route="/api/moments/{id}",status="5xx"}"#;
    assert!(value(&text, no_error).is_some());

    // Only this test reads the database for them.
    for (line, expected) in [
        (r#"omohide_posts{media="photo"}"#, 1.0),
        (r#"omohide_posts{media="video"}"#, 0.0),
        (r#"omohide_problem{problem="disk"}"#, 1.0),
        (r#"omohide_problem{problem="backup"}"#, 0.0),
        ("omohide_encryption_enabled", 0.0),
        ("omohide_people", 0.0),
    ] {
        assert_eq!(value(&text, line), Some(expected), "{line}");
    }
    assert!(value(&text, "omohide_database_bytes").unwrap() > 0.0);

    // Every label is one that stands here. None may be called job, instance, namespace, pod,
    // container, service or endpoint: Prometheus puts those on by itself, and renames ours.
    let mut labels: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('{')?.1.rsplit_once('}'))
        .flat_map(|(labels, _)| labels.split("\","))
        .filter_map(|label| Some(label.split_once('=')?.0))
        .collect();
    labels.sort_unstable();
    labels.dedup();
    let known = [
        "kind", "le", "media", "method", "problem", "remote", "result", "route", "stage", "state",
        "status", "version", "via",
    ];
    assert!(
        labels.iter().all(|label| known.contains(label)),
        "{labels:?}"
    );
}

#[tokio::test]
async fn failures_are_counted() {
    // Nobody listens there.
    let state = test_state("http://127.0.0.1:1", None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let newcomer = session_cookie(&state, None, "U2").await;
    let app = build_router(state);
    let lines = [
        r#"omohide_uploads_total{media="video",stage="failed"}"#,
        r#"omohide_calls_total{remote="google",result="no_answer"}"#,
        r#"omohide_wrong_codes_total{kind="invite"}"#,
        r#"omohide_wrong_codes_total{kind="number"}"#,
        r#"omohide_logins_total{result="cancelled"}"#,
        r#"omohide_logins_total{result="other_browser"}"#,
        r#"omohide_http_requests_total{method="POST",route="/api/uploads/init",status="5xx"}"#,
    ];
    let before = lines.map(now);
    for (method, uri, cookie, body) in [
        (
            "POST",
            "/api/uploads/init",
            &cookie,
            json!({ "mime_type": "video/mp4", "media_type": "video", "size_bytes": 9 }),
        ),
        (
            "POST",
            "/api/auth/join/options",
            &newcomer,
            json!({ "invite_code": "wrong" }),
        ),
        (
            "POST",
            "/api/auth/number/redeem",
            &newcomer,
            json!({ "number": "x" }),
        ),
        (
            "GET",
            "/api/auth/line/callback?error=access_denied",
            &newcomer,
            json!({}),
        ),
        (
            "GET",
            "/api/auth/line/callback?code=x",
            &newcomer,
            json!({}),
        ),
    ] {
        call(
            &app,
            request(method, uri, cookie),
            Body::from(body.to_string()),
        )
        .await;
    }
    for (line, before) in lines.iter().zip(before) {
        assert!(now(line) > before, "{line}");
    }
}
