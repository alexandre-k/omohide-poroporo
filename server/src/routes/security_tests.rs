//! What every address has in common: who gets an answer, and what browsers are told about it.

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state, text_of},
    test_drive::{Fault, start_fake_drive},
};

/// Addresses that answer without a login. Everything else has to refuse.
const FOR_EVERYBODY: [&str; 7] = [
    "GET /healthz",
    "GET /api/auth/line/start",
    "GET /api/auth/line/callback",
    "GET /api/auth/me",
    "POST /api/auth/logout",
    // Take a secret of their own: the number on another screen, and the id of a phone.
    "POST /api/auth/number/redeem",
    "POST /api/push/received/{id}",
];
/// Take the invite code from somebody who logged in with LINE and has not joined yet.
const FOR_JOINING: [&str; 3] = [
    "POST /api/auth/join/options",
    "POST /api/auth/join",
    "POST /api/auth/found",
];

/// Every method and path in `build_router`, so that a new one cannot be left out here.
fn addresses() -> Vec<String> {
    let source = include_str!("mod.rs");
    let mut found = Vec::new();
    for route in source.split(".route(").skip(1) {
        let mut parts = route.splitn(3, '"');
        let (_, path, rest) = (parts.next(), parts.next().unwrap(), parts.next().unwrap());
        let handlers = rest.split(".layer(").next().unwrap();
        for method in ["get", "post", "put", "patch", "delete"] {
            let is_there = handlers
                .match_indices(&format!("{method}("))
                .any(|(at, _)| {
                    !handlers[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_')
                });
            if is_there {
                found.push(format!("{} {path}", method.to_uppercase()));
            }
        }
    }
    found
}

/// A body that every address can read, so that it gets as far as asking who is there.
fn any_body() -> String {
    json!({
        "mime_type": "image/jpeg", "media_type": "photo", "upload_id": "u-1", "people": [],
        "caption": "", "notify_subscribers": false, "short_name": "だれか", "role": "member",
        "invite_code": "wrong", "member_id": "taro", "scope": "moment", "target_ids": ["m-1"],
        "moment_ids": [], "files": [], "body": "a", "enabled": true, "everything": true,
        "number": "000000", "endpoint": "https://web.push.apple.com/a",
        "keys": { "p256dh": "", "auth": "" },
    })
    .to_string()
}

#[tokio::test]
async fn every_address_asks_who_is_there() {
    let (base, _drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let not_joined = session_cookie(&state, None, "U-new").await;
    // As if their login had been left behind when they were removed.
    let removed = session_cookie(&state, Some("taro"), "U-taro").await;
    sqlx::query("UPDATE members SET retired = 1, removed_at = 1 WHERE id = 'taro'")
        .execute(&state.db)
        .await
        .unwrap();
    let app = build_router(state);

    let addresses = addresses();
    assert!(addresses.len() > 50, "{addresses:?}");
    for known in FOR_EVERYBODY.iter().chain(&FOR_JOINING) {
        assert!(addresses.iter().any(|a| a == known), "{known} is gone");
    }
    for address in &addresses {
        if FOR_EVERYBODY.contains(&address.as_str()) {
            continue;
        }
        let (method, path) = address.split_once(' ').unwrap();
        let path = match path {
            "/api/reactions" => "/api/reactions?moments=m-1".to_string(),
            "/api/albums/{member_id}" => "/api/albums/hanako?version=1".to_string(),
            path => path
                .replace("{member_id}", "hanako")
                .replace("{id}", "m-1")
                .replace("{token}", "t"),
        };
        for (who, cookie) in [("nobody", ""), ("new", &not_joined), ("removed", &removed)] {
            let answer = call(&app, request(method, &path, cookie), any_body().into()).await;
            let status = answer.status();
            let refused = match (path.as_str(), status) {
                // Says that the link is unknown before it asks anyone to log in.
                ("/api/s/t", StatusCode::NOT_FOUND) => true,
                (_, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => true,
                _ => false,
            };
            assert!(refused, "{address} answers {who} with {status}");
        }
    }
}

async fn post(app: &Router, cookie: &str, media_type: &str, mime_type: &str) -> String {
    let init = json!({
        "mime_type": mime_type, "thumb_mime_type": mime_type, "media_type": media_type,
    });
    let init = call(
        app,
        request("POST", "/api/uploads/init", cookie),
        init.to_string().into(),
    );
    let init = json_of(init.await).await;
    for target in ["media", "thumb"] {
        let url = init[target]["upload_url"].as_str().unwrap();
        let sent = call(app, request("PUT", url, cookie), "a file".into()).await;
        assert_eq!(sent.status(), StatusCode::OK);
    }
    let commit = json!({
        "upload_id": init["upload_id"], "people": ["taro"], "caption": "",
        "notify_subscribers": false,
    });
    let moment = call(
        app,
        request("POST", "/api/moments", cookie),
        commit.to_string().into(),
    );
    json_of(moment.await).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_post_is_shown_as_a_picture_or_a_film_and_as_nothing_else() {
    let (base, _drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);

    const A_FILE: &str = "application/octet-stream";
    for (media_type, sent_as, shown_as) in [
        ("photo", "image/jpeg", "image/jpeg"),
        ("photo", "image/heic", "image/heic"),
        ("video", "video/quicktime", "video/quicktime"),
        ("video", "video/webm;codecs=vp9", "video/webm"),
        ("photo", "application/octet-stream", A_FILE),
        ("photo", "text/html", A_FILE),
        ("photo", "image/svg+xml", A_FILE),
        ("photo", "image/SVG+XML; charset=utf-8", A_FILE),
        ("photo", "image/png, text/html", A_FILE),
        ("photo", "image/", A_FILE),
        ("video", "video/x+xml", A_FILE),
        ("video", "application/xhtml+xml", A_FILE),
    ] {
        let id = post(&app, &cookie, media_type, sent_as).await;
        for variant in ["", "?variant=thumb", "?download=1"] {
            let uri = format!("/api/media/{id}{variant}");
            let answer = call(&app, request("GET", &uri, &cookie), Body::empty()).await;
            assert_eq!(answer.status(), StatusCode::OK);
            let headers = answer.headers();
            assert_eq!(headers[header::CONTENT_TYPE], shown_as, "{sent_as} {uri}");
            assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        }
    }
}

/// The parts of a policy, by name.
fn policy(headers: &HeaderMap) -> impl Fn(&str) -> String {
    let policy = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
    let policy = policy.to_string();
    move |name| {
        policy
            .split("; ")
            .find_map(|part| part.strip_prefix(name)?.strip_prefix(' '))
            .unwrap_or_else(|| panic!("no {name} in {policy}"))
            .to_string()
    }
}

#[tokio::test]
async fn the_page_runs_only_its_own_scripts_and_in_no_other_page() {
    let dir = std::env::temp_dir().join(format!("omohide-page-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // The real one, whose own script has to keep working.
    let page = include_str!("../../../index.html");
    std::fs::write(dir.join("index.html"), page).unwrap();
    std::fs::write(dir.join("sw.js"), "").unwrap();
    let app = build_router(test_state("http://127.0.0.1:9", dir.to_str()).await);

    let answer = call(&app, request("GET", "/", ""), Body::empty()).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let policy = policy(answer.headers());
    let (_, script) = page.split_once("<script>").unwrap();
    let (script, rest) = script.split_once("</script>").unwrap();
    assert!(!rest.contains("<script>"), "the page has one script in it");
    let hash = STANDARD.encode(Sha256::digest(script));
    assert_eq!(policy("script-src"), format!("'self' 'sha256-{hash}'"));
    assert_eq!(policy("frame-ancestors"), "'none'");
    assert_eq!(policy("base-uri"), "'none'");
    // What the page needs from elsewhere: its letters, LINE's portraits, and Drive for uploads.
    assert!(policy("style-src").contains("https://fonts.googleapis.com"));
    assert!(policy("font-src").contains("https://fonts.gstatic.com"));
    assert!(policy("img-src").contains("https:"));
    assert!(policy("connect-src").contains("https://www.googleapis.com"));
    // The service worker loads from Drive, and has to be told the same.
    let worker = call(&app, request("GET", "/sw.js", ""), Body::empty()).await;
    assert_eq!(
        worker.headers()[header::CONTENT_SECURITY_POLICY],
        answer.headers()[header::CONTENT_SECURITY_POLICY]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn every_answer_says_how_to_treat_it() {
    let app = build_router(test_state("http://127.0.0.1:9", None).await);
    for uri in ["/healthz", "/api/auth/me", "/api/family", "/nothing"] {
        let answer = call(&app, request("GET", uri, ""), Body::empty()).await;
        for (name, value) in [
            ("x-content-type-options", "nosniff"),
            ("x-frame-options", "DENY"),
            ("referrer-policy", "same-origin"),
            ("strict-transport-security", "max-age=31536000"),
        ] {
            assert_eq!(answer.headers()[name], value, "{uri}");
        }
    }
}

#[tokio::test]
async fn an_error_from_outside_is_told_without_its_details() {
    let (base, drive) = start_fake_drive().await;
    let state = test_state(&base, None).await;
    let cookie = session_cookie(&state, Some("hanako"), "U1").await;
    let app = build_router(state);
    drive.lock().fault = Some(Fault::Refuse);

    let init = json!({ "mime_type": "image/jpeg", "media_type": "photo", "size_bytes": 5 });
    let req = request("POST", "/api/uploads/init", &cookie);
    let answer = call(&app, req, init.to_string().into()).await;
    assert_eq!(answer.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(text_of(answer).await, r#"{"error":"Storage error"}"#);
}
