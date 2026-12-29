//! The album's own notifications, with a fake push service and invented phones.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    routing::post,
};
use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
};
use crate::{
    auth::session::{OAuthStatePayload, hash_session_token, sign_oauth_payload},
    backup::{self, BackupStore, StoredBackup},
    db,
    error::AppError,
    notify::{MomentCreatedEvent, Notifier, NotifyTargets, line_messaging::LineMessagingNotifier},
    on_this_day::{self, Outcome},
    push::{NewSubscription, phone::Phone},
    state::AppState,
};

/// What the push service answers, and (phone, message) of all it accepted.
#[derive(Default)]
struct FakeService {
    answer: Option<StatusCode>,
    accepted: Vec<(String, Value)>,
}

type Service = Arc<Mutex<FakeService>>;

/// Every phone's id is also the seed of its keys.
async fn push_service() -> (Service, String) {
    async fn take(
        State(service): State<Service>,
        Path(phone): Path<String>,
        headers: HeaderMap,
        body: Bytes,
    ) -> StatusCode {
        let mut service = service.lock().unwrap();
        if let Some(status) = service.answer {
            return status;
        }
        assert_eq!(headers[header::CONTENT_ENCODING], "aes128gcm");
        assert!(headers.contains_key("ttl"));
        let signed = headers[header::AUTHORIZATION].to_str().unwrap();
        assert!(signed.starts_with("vapid t="), "{signed}");
        let text = Phone::new(phone.parse().unwrap()).decrypt(&body);
        service
            .accepted
            .push((phone, serde_json::from_slice(&text).unwrap()));
        StatusCode::CREATED
    }
    let service = Service::default();
    let router = Router::new()
        .route("/{phone}", post(take))
        .with_state(service.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (service, base)
}

/// Passes on who would get a LINE message.
struct FakeLine(UnboundedSender<Vec<String>>);

#[async_trait]
impl Notifier for FakeLine {
    fn name(&self) -> &'static str {
        "fake"
    }
    async fn send(&self, _: &MomentCreatedEvent, targets: &NotifyTargets) -> anyhow::Result<()> {
        Ok(self.0.send(targets.line_user_ids.clone())?)
    }
}

struct Album {
    state: AppState,
    service: Service,
    base: String,
    line: UnboundedReceiver<Vec<String>>,
}

impl Album {
    /// Hanako posts, Taro looks. Both have joined with LINE.
    async fn new() -> Self {
        let mut state = test_state("http://unused", None).await;
        for (id, line_id) in [("hanako", "U-hanako"), ("taro", "U-taro")] {
            assert_eq!(
                db::claim_member(&state.db, id, line_id, "").await.unwrap(),
                db::Claim::Done
            );
        }
        let (tx, line) = unbounded_channel();
        Arc::get_mut(&mut state.notifier)
            .unwrap()
            .replace_notifiers(Arc::new(FakeLine(tx)));
        let (service, base) = push_service().await;
        Self {
            state,
            service,
            base,
            line,
        }
    }

    /// Allows notifications on a new phone. Returns its Cookie header.
    async fn allow(&self, member: &str, phone: u8) -> String {
        let cookie = session_cookie(&self.state, Some(member), &format!("U-{member}")).await;
        self.allow_signed_in(member, phone, &cookie).await;
        cookie
    }

    /// Not through the route, which takes real push services only.
    async fn allow_signed_in(&self, member: &str, phone: u8, cookie: &str) {
        let (p256dh, auth) = Phone::new(phone).keys();
        let new = NewSubscription {
            session_id: &hash_session_token(cookie.split_once('=').unwrap().1),
            member_id: member,
            endpoint: &format!("{}/{phone}", self.base),
            p256dh: &p256dh,
            auth: &auth,
        };
        self.state.notifier.push.subscribe(new).await.unwrap();
    }

    /// The phone shows the newest notification and says so.
    async fn confirm(&self) {
        let (_, last) = self.accepted().pop().unwrap();
        let receipt = last["notification"]["data"]["receipt"].as_str().unwrap();
        let app = build_router(self.state.clone());
        let uri = format!("/api/push/received/{receipt}");
        // Nobody needs to be signed in for this.
        let res = call(&app, request("POST", &uri, ""), Body::empty()).await;
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
    }

    fn accepted(&self) -> Vec<(String, Value)> {
        self.service.lock().unwrap().accepted.clone()
    }

    fn answer(&self, status: Option<StatusCode>) {
        self.service.lock().unwrap().answer = status;
    }

    /// Hanako posts a photo. Returns who gets it on LINE.
    async fn post_photo(&mut self, id: &str) -> Vec<String> {
        insert_photo(&self.state, id, Utc::now().timestamp()).await;
        self.state.notifier.spawn_send(
            MomentCreatedEvent {
                moment_id: id.into(),
                author_name: "見本 花子".into(),
                target_label: "そら".into(),
                media_label: "写真".into(),
                is_video: false,
                caption: "ひみつのキャプション".into(),
                deep_link: format!("https://album.test/?moment={id}"),
            },
            NotifyTargets {
                line_user_ids: vec!["U-taro".into()],
                send_ntfy: false,
            },
        );
        self.line.recv().await.unwrap()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }
}

async fn insert_photo(state: &AppState, id: &str, taken: i64) {
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
         VALUES (?, 'hanako', 'photo', 't', 'ひみつのキャプション', 'gdrive', ?, 'image/jpeg', ?, ?)",
    )
    .bind(id)
    .bind(id)
    .bind(taken)
    .bind(Utc::now().timestamp())
    .execute(&state.db)
    .await
    .unwrap();
}

const ON_LINE: [&str; 1] = ["U-taro"];
const NOBODY: [&str; 0] = [];

#[tokio::test]
async fn whoever_does_nothing_keeps_getting_line_messages() {
    let mut album = Album::new().await;
    assert_eq!(album.post_photo("a").await, ON_LINE);
    assert!(album.accepted().is_empty());
}

#[tokio::test]
async fn line_stops_only_once_the_phone_has_shown_a_notification() {
    let mut album = Album::new().await;
    album.allow("taro", 1).await;
    let welcome = album.accepted();
    assert_eq!(welcome.len(), 1);
    assert_eq!(welcome[0].1["notification"]["tag"], "welcome");

    // It was accepted, but nobody knows yet whether the phone showed it. Better twice than never.
    assert_eq!(album.post_photo("a").await, ON_LINE);
    assert_eq!(album.accepted().len(), 2);
    assert!(!album.state.notifier.push.reaches("taro").await.unwrap());

    album.confirm().await;
    assert!(album.state.notifier.push.reaches("taro").await.unwrap());
    assert_eq!(album.post_photo("b").await, NOBODY);
    assert_eq!(album.accepted().len(), 3);
}

#[tokio::test]
async fn a_locked_phone_shows_no_caption_and_no_childs_name() {
    let mut album = Album::new().await;
    album.allow("taro", 1).await;
    album.post_photo("a").await;
    let (_, message) = album.accepted().pop().unwrap();
    let shown = &message["notification"];
    assert_eq!(shown["title"], "はなこが写真を追加しました");
    assert_eq!(shown["navigate"], "https://album.test/?moment=a");
    assert_eq!(shown["data"]["url"], shown["navigate"]);
    assert_eq!(
        (&message["web_push"], &message["mutable"]),
        (&json!(8030), &json!(true))
    );
    let text = message.to_string();
    assert!(!text.contains("ひみつ") && !text.contains("そら"), "{text}");
}

#[tokio::test]
async fn the_person_who_posts_and_whoever_switched_it_off_get_nothing() {
    let mut album = Album::new().await;
    album.allow("hanako", 1).await;
    album.confirm().await;
    album.allow("taro", 2).await;
    album.confirm().await;
    sqlx::query("UPDATE subscriber_settings SET enabled = 0 WHERE member_id = 'taro'")
        .execute(&album.state.db)
        .await
        .unwrap();
    album.post_photo("a").await;
    // Only the two welcomes.
    assert_eq!(album.accepted().len(), 2);
}

#[tokio::test]
async fn line_takes_over_when_the_phone_is_gone_or_the_service_fails() {
    let mut album = Album::new().await;
    album.allow("taro", 1).await;
    album.confirm().await;

    album.answer(Some(StatusCode::SERVICE_UNAVAILABLE));
    assert_eq!(album.post_photo("a").await, ON_LINE);
    // A failure on their side says nothing about the phone.
    assert!(album.state.notifier.push.reaches("taro").await.unwrap());
    album.answer(None);
    assert_eq!(album.post_photo("b").await, NOBODY);

    album.answer(Some(StatusCode::GONE));
    assert_eq!(album.post_photo("c").await, ON_LINE);
    assert_eq!(album.count("push_subscriptions").await, 0);
}

#[tokio::test]
async fn line_takes_over_when_the_phone_stays_silent_for_a_day() {
    let mut album = Album::new().await;
    album.allow("taro", 1).await;
    album.confirm().await;
    assert_eq!(album.post_photo("a").await, NOBODY);
    assert_eq!(album.post_photo("b").await, NOBODY);

    // Neither was confirmed, and now it is a day later.
    sqlx::query("UPDATE push_subscriptions SET unconfirmed_since = unconfirmed_since - 86400")
        .execute(&album.state.db)
        .await
        .unwrap();
    assert_eq!(album.post_photo("c").await, ON_LINE);
    // It still gets them, so it can come back by itself.
    album.confirm().await;
    assert_eq!(album.post_photo("d").await, NOBODY);
}

#[tokio::test]
async fn a_second_phone_that_works_is_enough() {
    let mut album = Album::new().await;
    album.allow("taro", 1).await;
    album.allow("taro", 2).await;
    // The second one's welcome.
    album.confirm().await;
    assert_eq!(album.post_photo("a").await, NOBODY);
    let phones: Vec<String> = album.accepted().into_iter().map(|(p, _)| p).collect();
    assert!(phones.contains(&"1".into()) && phones.contains(&"2".into()));
    assert_eq!(phones.len(), 4);
}

#[tokio::test]
async fn opening_the_album_again_keeps_the_subscription_and_a_new_key_starts_over() {
    let album = Album::new().await;
    let cookie = album.allow("taro", 1).await;
    album.confirm().await;
    album.allow_signed_in("taro", 1, &cookie).await;
    assert_eq!(album.accepted().len(), 1, "no second welcome");
    assert!(album.state.notifier.push.reaches("taro").await.unwrap());

    // Another SESSION_SECRET: this phone's subscription belongs to a key that is no longer there.
    sqlx::query("UPDATE push_subscriptions SET server_key = 'old'")
        .execute(&album.state.db)
        .await
        .unwrap();
    assert!(!album.state.notifier.push.reaches("taro").await.unwrap());
    album.allow_signed_in("taro", 1, &cookie).await;
    assert_eq!(album.accepted().len(), 2);
    album.confirm().await;
    assert!(album.state.notifier.push.reaches("taro").await.unwrap());
    assert_eq!(album.count("push_subscriptions").await, 1);
}

#[tokio::test]
async fn logging_out_or_turning_it_off_ends_it() {
    let album = Album::new().await;
    let app = build_router(album.state.clone());

    let cookie = album.allow("taro", 1).await;
    call(
        &app,
        request("POST", "/api/auth/logout", &cookie),
        Body::empty(),
    )
    .await;
    assert_eq!(album.count("push_subscriptions").await, 0);

    let cookie = album.allow("taro", 1).await;
    let off = request("DELETE", "/api/push/subscription", &cookie);
    assert_eq!(
        call(&app, off, Body::empty()).await.status(),
        StatusCode::OK
    );
    assert_eq!(album.count("push_subscriptions").await, 0);
}

/// Counts the phones in the copy it is given.
#[derive(Default)]
struct PhonesInBackup(Mutex<Option<i64>>);

#[async_trait]
impl BackupStore for PhonesInBackup {
    async fn list_backups(&self) -> Result<Vec<StoredBackup>, AppError> {
        Ok(Vec::new())
    }
    async fn save_backup(&self, _: &str, file: &std::path::Path) -> Result<(), AppError> {
        let copy = SqlitePool::connect(&format!("sqlite://{}", file.display())).await?;
        let phones = sqlx::query_scalar("SELECT COUNT(*) FROM push_subscriptions")
            .fetch_one(&copy)
            .await?;
        *self.0.lock().unwrap() = Some(phones);
        Ok(())
    }
    async fn delete_backup(&self, _: &StoredBackup) -> Result<(), AppError> {
        Ok(())
    }
}

#[tokio::test]
async fn the_backup_holds_no_phones() {
    let album = Album::new().await;
    album.allow("taro", 1).await;
    let seen = PhonesInBackup::default();
    let day = "2026-12-29".parse().unwrap();
    backup::run(&album.state.db, &seen, day).await.unwrap();
    assert_eq!(*seen.0.lock().unwrap(), Some(0));
    assert_eq!(album.count("push_subscriptions").await, 1);
}

#[tokio::test]
async fn only_the_family_can_subscribe_and_only_with_a_real_push_service() {
    let album = Album::new().await;
    let app = build_router(album.state.clone());
    let (p256dh, auth) = Phone::new(1).keys();
    let body = |endpoint: &str, auth: &str| {
        let keys = json!({ "p256dh": p256dh, "auth": auth });
        Body::from(json!({ "endpoint": endpoint, "keys": keys }).to_string())
    };
    let uri = "/api/push/subscription";
    let good = "https://web.push.apple.com/abc";

    let res = call(&app, request("PUT", uri, ""), body(good, &auth)).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let stranger = session_cookie(&album.state, None, "U-stranger").await;
    let res = call(&app, request("PUT", uri, &stranger), body(good, &auth)).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let taro = session_cookie(&album.state, Some("taro"), "U-taro").await;
    for (endpoint, auth) in [("http://10.0.0.1/", auth.as_str()), (good, "short")] {
        let res = call(&app, request("PUT", uri, &taro), body(endpoint, auth)).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }
    assert_eq!(album.count("push_subscriptions").await, 0);
    let status = json_of(call(&app, request("GET", "/api/push", &taro), Body::empty()).await).await;
    assert_eq!(status["receiving"], false);
    assert_eq!(status["key"], album.state.notifier.push.public_key());
}

/// The only photo of the day was taken a year earlier.
#[tokio::test]
async fn memories_come_once_and_not_on_line_as_well() {
    let album = Album::new().await;
    album.allow("taro", 1).await;
    album.confirm().await;
    let day: NaiveDate = "2026-12-29".parse().unwrap();
    // Noon in Japan on December 29, 2025.
    insert_photo(&album.state, "a", 1_766_977_200).await;

    // Hanako's message needs LINE, which does not answer. That is tried again later.
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let line = LineMessagingNotifier::new("token".into(), http).with_base_url("http://127.0.0.1:1");
    assert!(on_this_day::run(&album.state, &line, day).await.is_err());
    assert!(on_this_day::run(&album.state, &line, day).await.is_err());
    let accepted = album.accepted();
    assert_eq!(accepted.len(), 2, "one welcome, one memory");
    let shown = &accepted[1].1["notification"];
    assert_eq!(shown["title"], "12月29日、あの日の思い出");
    assert_eq!(shown["navigate"], "https://album.test/?memories=2026-12-29");

    // Once nobody is left for LINE, its answer is not needed.
    sqlx::query("UPDATE subscriber_settings SET notify_memories = 0 WHERE member_id = 'hanako'")
        .execute(&album.state.db)
        .await
        .unwrap();
    let outcome = on_this_day::run(&album.state, &line, day).await.unwrap();
    assert_eq!(outcome, Outcome::AlreadySent);
    let next_year = "2027-12-29".parse().unwrap();
    let outcome = on_this_day::run(&album.state, &line, next_year).await;
    assert_eq!(outcome.unwrap(), Outcome::Sent { people: 1 });
}

async fn expiry(state: &AppState, cookie: &str) -> i64 {
    sqlx::query_scalar("SELECT expires_at - ? FROM sessions WHERE id_hash = ?")
        .bind(Utc::now().timestamp())
        .bind(hash_session_token(cookie.split_once('=').unwrap().1))
        .fetch_one(&state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn whoever_keeps_visiting_stays_signed_in() {
    let album = Album::new().await;
    let app = build_router(album.state.clone());
    let cookie = session_cookie(&album.state, Some("taro"), "U-taro").await;
    let me = || call(&app, request("GET", "/api/auth/me", &cookie), Body::empty());
    // The test album's logins last one day.
    assert!(!me().await.headers().contains_key(header::SET_COOKIE));

    sqlx::query("UPDATE sessions SET expires_at = expires_at - 86000")
        .execute(&album.state.db)
        .await
        .unwrap();
    let mut state = album.state.clone();
    let mut config = (*state.config).clone();
    config.session_ttl_days = 30;
    state.config = Arc::new(config);
    let app = build_router(state.clone());
    let res = call(&app, request("GET", "/api/auth/me", &cookie), Body::empty()).await;
    let set = res.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(
        set.starts_with(&cookie) && set.contains("Max-Age=2592000"),
        "{set}"
    );
    assert!(expiry(&state, &cookie).await > 29 * 86_400);
}

#[tokio::test]
async fn a_number_from_safari_signs_in_the_saved_album() {
    let album = Album::new().await;
    let app = build_router(album.state.clone());
    let redeem = |number: &str| {
        let body = Body::from(json!({ "number": number }).to_string());
        call(&app, request("POST", "/api/auth/number/redeem", ""), body)
    };
    let res = call(&app, request("POST", "/api/auth/number", ""), Body::empty()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let safari = session_cookie(&album.state, Some("taro"), "U-taro").await;
    let shown = call(
        &app,
        request("POST", "/api/auth/number", &safari),
        Body::empty(),
    )
    .await;
    let number = json_of(shown).await["number"].as_str().unwrap().to_string();

    let wrong = if number == "000000" {
        "111111"
    } else {
        "000000"
    };
    assert_eq!(redeem(wrong).await.status(), StatusCode::FORBIDDEN);
    let res = redeem(&format!(" {number} ")).await;
    let set = res.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(set.contains("HttpOnly") && set.contains("Secure"), "{set}");
    let saved_album = set.split(';').next().unwrap().to_string();
    assert_ne!(saved_album, safari);
    let me = call(
        &app,
        request("GET", "/api/auth/me", &saved_album),
        Body::empty(),
    )
    .await;
    assert_eq!(json_of(me).await["member"]["id"], "taro");

    assert_eq!(redeem(&number).await.status(), StatusCode::FORBIDDEN);
}

/// LINE comes back to Safari when the login started in the saved album.
#[tokio::test]
async fn a_login_that_lands_in_another_browser_is_refused_but_can_be_tried_again() {
    let album = Album::new().await;
    let app = build_router(album.state.clone());
    let started = OAuthStatePayload {
        state: "another-login".into(),
        nonce: String::new(),
        code_verifier: String::new(),
        exp: Utc::now().timestamp() + 600,
        share: None,
    };
    let other_login = sign_oauth_payload(&album.state.config.session_secret, &started).unwrap();
    for cookie in ["".to_string(), format!("omohide_oauth={other_login}")] {
        let uri = "/api/auth/line/callback?code=c&state=s";
        let res = call(&app, request("GET", uri, &cookie), Body::empty()).await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers()[header::LOCATION],
            "https://album.test/?auth_error=browser"
        );
        assert!(!res.headers().contains_key(header::SET_COOKIE));
    }
}

/// The LINE app opens its answer in the iPhone's default browser. Only the browser that started
/// the login can finish it, so the answer goes back there, and nobody is logged in on the way.
#[tokio::test]
async fn a_login_goes_back_to_the_browser_it_started_in() {
    const SAFARI: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1";
    let album = Album::new().await;
    let app = build_router(album.state.clone());
    let get = |uri: String, cookie: String| {
        let app = app.clone();
        async move { call(&app, request("GET", &uri, &cookie), Body::empty()).await }
    };
    let start = request("GET", "/api/auth/line/start", "").header(header::USER_AGENT, SAFARI);
    let started = call(&app, start, Body::empty()).await;
    let cookie = started.headers()[header::SET_COOKIE].to_str().unwrap();
    let safari = cookie.split(';').next().unwrap().to_string();
    let to_line = started.headers()[header::LOCATION].to_str().unwrap();
    let state = to_line.split("&state=").nth(1).unwrap();
    let state = state.split('&').next().unwrap().to_string();
    assert!(state.starts_with("safari-") && state.len() > 32, "{state}");

    // The default browser, not logged in and logged in, with its own unfinished login.
    let own_login = sign_oauth_payload(
        &album.state.config.session_secret,
        &OAuthStatePayload {
            state: "another-login".into(),
            nonce: String::new(),
            code_verifier: String::new(),
            exp: Utc::now().timestamp() + 600,
            share: None,
        },
    )
    .unwrap();
    let logged_in = session_cookie(&album.state, Some("taro"), "U-taro").await;
    for cookie in [
        String::new(),
        logged_in,
        format!("omohide_oauth={own_login}"),
    ] {
        for (answer, passed) in [
            ("code=c%26d", "code=c%26d"),
            ("error=no&error_description=No", "error=no"),
        ] {
            let uri = format!("/api/auth/line/callback?{answer}&state={state}");
            let res = get(uri.clone(), cookie.clone()).await;
            assert_eq!(
                res.headers()[header::LOCATION].to_str().unwrap(),
                format!("https://album.test/?return_to=safari#{passed}&state={state}")
            );
            assert!(!res.headers().contains_key(header::SET_COOKIE));
        }
    }

    // Safari has the cookie and goes on as always. This answer is a refusal.
    let refusal = format!("/api/auth/line/callback?error=no&state={state}&passed_on=1");
    let res = get(refusal, safari).await;
    assert_eq!(
        res.headers()[header::LOCATION],
        "https://album.test/?auth_error=no"
    );

    // A private tab in Safari has its own cookies: no login, and no second round either.
    let private = format!("/api/auth/line/callback?code=c&state={state}&passed_on=1");
    let res = get(private, String::new()).await;
    assert_eq!(
        res.headers()[header::LOCATION],
        "https://album.test/?auth_error=browser"
    );
    assert!(!res.headers().contains_key(header::SET_COOKIE));
}
