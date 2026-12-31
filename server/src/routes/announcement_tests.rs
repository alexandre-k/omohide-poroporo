//! One notification for everything posted together.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{Router, body::Body, http::StatusCode, response::Response};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::start_fake_drive,
};
use crate::{
    notify::{MomentCreatedEvent, Notifier, NotifyTargets},
    state::AppState,
};

/// Keeps what would be sent, with how many people it goes to.
#[derive(Default)]
struct Outbox(Mutex<Vec<(MomentCreatedEvent, usize)>>);

#[async_trait]
impl Notifier for Outbox {
    fn name(&self) -> &'static str {
        "outbox"
    }

    async fn send(
        &self,
        event: &MomentCreatedEvent,
        targets: &NotifyTargets,
    ) -> anyhow::Result<()> {
        let to = targets.line_user_ids.len();
        self.0.lock().unwrap().push((event.clone(), to));
        Ok(())
    }
}

struct Family {
    state: AppState,
    app: Router,
    outbox: Arc<Outbox>,
    hanako: String,
    taro: String,
}

impl Family {
    async fn new() -> Self {
        let (base, _) = start_fake_drive().await;
        let mut state = test_state(&base, None).await;
        let outbox = Arc::new(Outbox::default());
        Arc::get_mut(&mut state.notifier)
            .unwrap()
            .replace_notifiers(outbox.clone());
        for (member, line) in [("hanako", "U1"), ("taro", "U2")] {
            sqlx::query("UPDATE members SET line_user_id = ? WHERE id = ?")
                .bind(line)
                .bind(member)
                .execute(&state.db)
                .await
                .unwrap();
            sqlx::query("INSERT OR IGNORE INTO subscriber_settings (member_id) VALUES (?)")
                .bind(member)
                .execute(&state.db)
                .await
                .unwrap();
        }
        Family {
            hanako: session_cookie(&state, Some("hanako"), "U1").await,
            taro: session_cookie(&state, Some("taro"), "U2").await,
            app: build_router(state.clone()),
            state,
            outbox,
        }
    }

    async fn send(&self, uri: &str, body: Value) -> Response {
        let req = request("POST", uri, &self.hanako);
        call(&self.app, req, Body::from(body.to_string())).await
    }

    async fn post(&self, kind: &str, people: &[&str], caption: &str, notify: bool) -> String {
        let mime = if kind == "video" {
            "video/mp4"
        } else {
            "image/jpeg"
        };
        let init = json!({ "mime_type": mime, "media_type": kind });
        let init = json_of(self.send("/api/uploads/init", init).await).await;
        let put = request(
            "PUT",
            init["media"]["upload_url"].as_str().unwrap(),
            &self.hanako,
        );
        json_of(call(&self.app, put, Body::from("x")).await).await;
        let commit = json!({
            "upload_id": init["upload_id"], "people": people, "caption": caption,
            "duration_sec": (kind == "video").then_some(84), "notify_subscribers": notify,
        });
        let moment = json_of(self.send("/api/moments", commit).await).await;
        moment["id"].as_str().unwrap().to_string()
    }

    async fn announce(&self, ids: &[&String]) -> Value {
        let res = self.send("/api/moments/announce", json!({ "moment_ids": ids }));
        json_of(res.await).await["announced"].clone()
    }

    async fn sent(&self) -> Vec<(MomentCreatedEvent, usize)> {
        // Sending happens in the background.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        self.outbox.0.lock().unwrap().clone()
    }

    async fn listed(&self) -> Vec<Value> {
        let req = request("GET", "/api/notifications", &self.taro);
        let list = json_of(call(&self.app, req, Body::empty()).await).await;
        list.as_array().unwrap().clone()
    }
}

#[tokio::test]
async fn a_batch_sends_one_message_to_each_person() {
    let family = Family::new().await;
    let first = family.post("photo", &["taro"], "運動会", false).await;
    let second = family
        .post("photo", &["sora", "taro"], "運動会", false)
        .await;
    let video = family.post("video", &[], "運動会", false).await;
    assert!(family.sent().await.is_empty());

    assert_eq!(family.announce(&[&first, &second, &video]).await, true);
    let sent = family.sent().await;
    assert_eq!(sent.len(), 1);
    let (event, people) = &sent[0];
    assert_eq!(*people, 1, "everyone but who posted");
    assert_eq!(event.media_label, "写真2枚と動画1本");
    assert_eq!(event.target_label, "そらとたろうとはなこ");
    assert_eq!(event.caption, "運動会");
    assert_eq!(event.moment_id, first);
    let listed = family.listed().await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["moment_id"], json!(first));

    // The phone did not hear the answer and asks again.
    assert_eq!(family.announce(&[&first, &second, &video]).await, false);
    assert_eq!(family.sent().await.len(), 1);
}

#[tokio::test]
async fn a_comment_on_the_photo_does_not_stand_in_for_the_message() {
    let family = Family::new().await;
    let id = family.post("photo", &[], "", false).await;
    let comment = json!({ "body": "いいね" });
    json_of(
        family
            .send(&format!("/api/moments/{id}/comments"), comment)
            .await,
    )
    .await;
    assert_eq!(family.announce(&[&id]).await, true);
}

#[tokio::test]
async fn different_captions_are_left_to_the_album() {
    let family = Family::new().await;
    let a = family.post("photo", &[], "朝", false).await;
    let b = family.post("photo", &[], "夜", false).await;
    family.announce(&[&a, &b]).await;
    let (event, _) = &family.sent().await[0];
    assert!(event.caption.contains("アルバムで見られます"));
    assert_eq!(event.media_label, "写真2枚");
}

#[tokio::test]
async fn a_page_from_before_the_update_still_announces_its_post() {
    let family = Family::new().await;
    let id = family.post("video", &["sora"], "うつぶせ遊び", true).await;
    let (event, _) = &family.sent().await[0];
    assert_eq!(event.media_label, "動画（1:24）");
    assert_eq!(event.target_label, "そら");
    assert_eq!(event.caption, "うつぶせ遊び");
    assert_eq!(family.announce(&[&id]).await, false);
}

#[tokio::test]
async fn old_or_foreign_photos_are_no_news() {
    let family = Family::new().await;
    let old = family.post("photo", &[], "", false).await;
    sqlx::query("UPDATE moments SET created_at = created_at - 2 * 86400")
        .execute(&family.state.db)
        .await
        .unwrap();
    let foreign = family.post("photo", &[], "", false).await;
    sqlx::query("UPDATE moments SET author_id = 'taro' WHERE id = ?")
        .bind(&foreign)
        .execute(&family.state.db)
        .await
        .unwrap();
    assert_eq!(family.announce(&[&old, &foreign]).await, false);
    assert_eq!(family.announce(&[]).await, false);
    let too_many = json!({ "moment_ids": vec!["m"; 101] });
    let refused = family.send("/api/moments/announce", too_many).await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert!(family.sent().await.is_empty());
}

#[tokio::test]
async fn a_photo_keeps_the_date_it_was_taken_unless_that_is_nonsense() {
    let family = Family::new().await;
    let now = chrono::Utc::now().timestamp();
    for (sent, kept) in [
        (1_722_666_000, true),
        (now + 400 * 86400, false),
        (-5, false),
    ] {
        let id = family.post("photo", &[], "", false).await;
        let upload: String = sqlx::query_scalar("SELECT id FROM uploads ORDER BY rowid DESC")
            .fetch_one(&family.state.db)
            .await
            .unwrap();
        // The same upload again, as if it had not been posted yet.
        for sql in [
            format!("DELETE FROM moments WHERE id = '{id}'"),
            format!("UPDATE uploads SET status = 'uploaded' WHERE id = '{upload}'"),
        ] {
            sqlx::raw_sql(&sql).execute(&family.state.db).await.unwrap();
        }
        let commit = json!({
            "upload_id": upload, "people": [], "caption": "", "notify_subscribers": false,
            "captured_at": sent,
        });
        let moment = json_of(family.send("/api/moments", commit).await).await;
        assert_eq!(moment["captured_at"] == json!(sent), kept, "{sent}");
    }
}

/// A copy saved on a phone carries the day it was saved. The family must not be told that
/// something happened on that day.
#[tokio::test]
async fn a_date_that_only_the_file_had_is_no_memory_until_someone_corrects_it() {
    let family = Family::new().await;
    // 3 August 2024, 15:00 in Japan.
    let taken = 1_722_664_800;
    let day = "2026-08-03".parse().unwrap();
    let memories = async || {
        let found = crate::on_this_day::moments_on(&family.state.db, day).await;
        found.unwrap().len()
    };
    for (is_guess, remembered) in [(true, 0), (false, 1)] {
        let id = family.post("photo", &[], "", false).await;
        let upload: String = sqlx::query_scalar("SELECT id FROM uploads ORDER BY rowid DESC")
            .fetch_one(&family.state.db)
            .await
            .unwrap();
        for sql in [
            format!("DELETE FROM moments WHERE id = '{id}'"),
            format!("UPDATE uploads SET status = 'uploaded' WHERE id = '{upload}'"),
        ] {
            sqlx::raw_sql(&sql).execute(&family.state.db).await.unwrap();
        }
        let commit = json!({
            "upload_id": upload, "people": [], "caption": "", "notify_subscribers": false,
            "captured_at": taken, "date_is_guess": is_guess,
        });
        let moment = json_of(family.send("/api/moments", commit).await).await;
        assert_eq!(moment["captured_at"], taken, "the timeline sorts by it");
        assert_eq!(memories().await, remembered);
    }
}
