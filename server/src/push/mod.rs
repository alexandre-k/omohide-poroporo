//! Notifications that the album itself shows on a phone, without LINE's monthly limit.
//!
//! A push service saying "accepted" does not mean that anybody saw something: Apple still accepts
//! notifications that were turned off in the iPhone's settings. So the phone confirms each one
//! (public/sw.js), and only somebody whose phone does that is left out of the LINE message.

mod crypto;

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use chrono::Utc;
use futures_util::future::join_all;
use reqwest::{StatusCode, Url, header};
use serde_json::json;
use sqlx::SqlitePool;
use uuid::Uuid;

use crypto::{PhoneKeys, ServerKey};

#[cfg(test)]
pub use crypto::phone;

use crate::metrics::{SendTo, Service};

/// After this long without a confirmation, LINE takes over again.
const CONFIRM_WITHIN_SECS: i64 = 24 * 3600;
/// How long the push service keeps a notification for a phone that is off.
const TTL_SECS: u32 = 7 * 24 * 3600;
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// Where browsers let notifications be sent: Apple, Google, Mozilla and Microsoft. A subscription
/// names its own address, and the server must not be sent anywhere else.
const PUSH_SERVICES: [&str; 4] = [
    "push.apple.com",
    "fcm.googleapis.com",
    "push.services.mozilla.com",
    "notify.windows.com",
];

/// What is shown. It appears on locked phones, so no captions and no children's names.
#[derive(Debug, Clone)]
pub struct Message {
    pub title: String,
    pub body: String,
    /// Opens on a tap.
    pub url: String,
    /// A newer one with the same tag replaces the older one.
    pub tag: String,
}

/// What a browser hands over when somebody allows notifications.
pub struct NewSubscription<'a> {
    pub session_id: &'a str,
    pub member_id: &'a str,
    pub endpoint: &'a str,
    pub p256dh: &'a str,
    pub auth: &'a str,
}

#[derive(sqlx::FromRow)]
struct Subscription {
    id: String,
    member_id: String,
    endpoint: String,
    p256dh: String,
    auth: String,
    unconfirmed_since: Option<i64>,
}

enum Answer {
    Accepted,
    /// The person removed the album from the phone, or took the permission back.
    Gone,
}

pub struct Push {
    db: SqlitePool,
    http: reqwest::Client,
    key: ServerKey,
    album_url: String,
}

impl Push {
    pub fn new(
        db: SqlitePool,
        http: reqwest::Client,
        session_secret: &str,
        album_url: &str,
    ) -> Self {
        Self {
            db,
            http,
            key: ServerKey::derive(session_secret),
            album_url: album_url.to_string(),
        }
    }

    pub fn public_key(&self) -> &str {
        &self.key.public
    }

    /// Whether notifications reach this person without LINE.
    pub async fn reaches(&self, member_id: &str) -> Result<bool, sqlx::Error> {
        Ok(self.reached_members().await?.contains(member_id))
    }

    /// Everybody whom notifications reach without LINE.
    pub async fn reached_members(&self) -> Result<HashSet<String>, sqlx::Error> {
        let everybody: Vec<String> = sqlx::query_scalar("SELECT id FROM members")
            .fetch_all(&self.db)
            .await?;
        let subscriptions = self.subscriptions(&everybody).await?;
        Ok(subscriptions
            .into_iter()
            .filter(confirms)
            .map(|s| s.member_id)
            .collect())
    }

    /// Keeps the subscription of a signed-in browser. One it did not have before gets a first
    /// notification, which the phone has to confirm before anything stops coming on LINE.
    pub async fn subscribe(&self, new: NewSubscription<'_>) -> Result<(), sqlx::Error> {
        let mut tx = self.db.begin().await?;
        sqlx::query("DELETE FROM push_subscriptions WHERE session_id = ? AND endpoint != ?")
            .bind(new.session_id)
            .bind(new.endpoint)
            .execute(&mut *tx)
            .await?;
        let known: Option<String> = sqlx::query_scalar(
            "SELECT id FROM push_subscriptions WHERE endpoint = ? AND server_key = ? AND member_id = ?",
        )
        .bind(new.endpoint)
        .bind(self.public_key())
        .bind(new.member_id)
        .fetch_optional(&mut *tx)
        .await?;
        let is_new = known.is_none();
        let id = known.unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        sqlx::query(
            "INSERT INTO push_subscriptions (id, session_id, member_id, endpoint, p256dh, auth, server_key)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(endpoint) DO UPDATE SET
                 unconfirmed_since = CASE WHEN id = excluded.id THEN unconfirmed_since ELSE 0 END,
                 id = excluded.id,
                 session_id = excluded.session_id,
                 member_id = excluded.member_id,
                 p256dh = excluded.p256dh,
                 auth = excluded.auth,
                 server_key = excluded.server_key",
        )
        .bind(&id)
        .bind(new.session_id)
        .bind(new.member_id)
        .bind(new.endpoint)
        .bind(new.p256dh)
        .bind(new.auth)
        .bind(self.public_key())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        if is_new {
            let welcome = Message {
                title: "お知らせが届くようになりました".into(),
                body: "新しい写真や動画が届くと、このようにお知らせします。".into(),
                url: format!("{}/", self.album_url),
                tag: "welcome".into(),
            };
            for subscription in self.subscriptions(&[new.member_id.to_string()]).await? {
                if subscription.id == id {
                    self.send(&subscription, &welcome).await;
                }
            }
        }
        Ok(())
    }

    pub async fn unsubscribe(&self, session_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM push_subscriptions WHERE session_id = ?")
            .bind(session_id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// A phone says that a notification arrived.
    pub async fn confirm(&self, subscription_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE push_subscriptions SET unconfirmed_since = NULL WHERE id = ?")
            .bind(subscription_id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Sends to every phone of these people. Returns who needs no LINE message.
    pub async fn send_to(
        &self,
        member_ids: &[String],
        message: &Message,
    ) -> Result<HashSet<String>, sqlx::Error> {
        let subscriptions = self.subscriptions(member_ids).await?;
        let sent = join_all(subscriptions.iter().map(|s| self.send(s, message))).await;
        Ok(subscriptions
            .into_iter()
            .zip(sent)
            .filter(|(s, accepted)| *accepted && confirms(s))
            .map(|(s, _)| s.member_id)
            .collect())
    }

    async fn subscriptions(&self, member_ids: &[String]) -> Result<Vec<Subscription>, sqlx::Error> {
        sqlx::query_as(
            "SELECT p.id, p.member_id, p.endpoint, p.p256dh, p.auth, p.unconfirmed_since
             FROM push_subscriptions p
             JOIN members m ON m.id = p.member_id
             WHERE p.server_key = ? AND m.retired = 0 AND m.can_login = 1
               AND p.member_id IN (SELECT value FROM json_each(?))",
        )
        .bind(self.public_key())
        .bind(json!(member_ids).to_string())
        .fetch_all(&self.db)
        .await
    }

    /// Whether the push service took it.
    async fn send(&self, to: &Subscription, message: &Message) -> bool {
        // Before sending, or a quick confirmation would be overwritten.
        let waiting = sqlx::query(
            "UPDATE push_subscriptions SET unconfirmed_since = COALESCE(unconfirmed_since, ?) WHERE id = ?",
        )
        .bind(Utc::now().timestamp())
        .bind(&to.id)
        .execute(&self.db)
        .await;
        let answer = match waiting {
            Ok(_) => self.post(to, message).await,
            Err(e) => Err(e.into()),
        };
        let (accepted, clean_up) = match answer {
            Ok(Answer::Accepted) => return true,
            Ok(Answer::Gone) => {
                tracing::info!(
                    member = to.member_id,
                    "a phone no longer takes notifications"
                );
                (
                    false,
                    sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(&to.id),
                )
            }
            Err(e) => {
                tracing::warn!(
                    member = to.member_id,
                    error = format!("{e:#}"),
                    "push notification failed"
                );
                // There is nothing for the phone to confirm.
                (
                    false,
                    sqlx::query("UPDATE push_subscriptions SET unconfirmed_since = ? WHERE id = ?")
                        .bind(to.unconfirmed_since)
                        .bind(&to.id),
                )
            }
        };
        if let Err(e) = clean_up.execute(&self.db).await {
            tracing::warn!(error = %e, "could not note a failed push notification");
        }
        accepted
    }

    async fn post(&self, to: &Subscription, message: &Message) -> Result<Answer> {
        // iPhones from iOS 18.4 show this by themselves, even if they have thrown away the
        // album's script (webkit.org, "Declarative Web Push"). Everywhere else sw.js shows it.
        let payload = json!({
            "web_push": 8030,
            "mutable": true,
            "notification": {
                "title": message.title,
                "body": message.body,
                "lang": "ja",
                "tag": message.tag,
                "navigate": message.url,
                "data": { "url": message.url, "receipt": to.id },
            },
        });
        let body =
            PhoneKeys::parse(&to.p256dh, &to.auth)?.encrypt(payload.to_string().as_bytes())?;
        let endpoint: Url = to.endpoint.parse().context("endpoint")?;
        let authorization = self.key.authorization(
            &endpoint.origin().ascii_serialization(),
            &self.album_url,
            Utc::now().timestamp(),
        );
        let response = self
            .http
            .post(endpoint)
            .timeout(SEND_TIMEOUT)
            .header(header::AUTHORIZATION, authorization)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::CONTENT_ENCODING, "aes128gcm")
            .header("TTL", TTL_SECS)
            .header("Urgency", "high")
            .body(body)
            .send_to(Service::Push)
            .await
            // The address is what lets somebody send to this phone.
            .map_err(reqwest::Error::without_url)?;
        let status = response.status();
        if matches!(status, StatusCode::NOT_FOUND | StatusCode::GONE) {
            return Ok(Answer::Gone);
        }
        let reason = match status.is_success() {
            true => String::new(),
            false => response.text().await.unwrap_or_default(),
        };
        ensure!(
            status.is_success(),
            "push service answered {status}: {reason}"
        );
        Ok(Answer::Accepted)
    }

    /// Tells the family about a new post, all but the person who made it. Returns the LINE ids of
    /// those who need no LINE message.
    pub async fn announce(&self, moment_id: &str, media_label: &str, url: &str) -> HashSet<String> {
        match self.try_announce(moment_id, media_label, url).await {
            Ok(reached) => reached,
            Err(e) => {
                tracing::warn!(error = %e, "push notifications failed, LINE gets everybody");
                HashSet::new()
            }
        }
    }

    async fn try_announce(
        &self,
        moment_id: &str,
        media_label: &str,
        url: &str,
    ) -> Result<HashSet<String>, sqlx::Error> {
        let author: Option<String> = sqlx::query_scalar(
            "SELECT m.short_name FROM moments mo JOIN members m ON m.id = mo.author_id WHERE mo.id = ?",
        )
        .bind(moment_id)
        .fetch_optional(&self.db)
        .await?;
        let Some(author) = author else {
            return Ok(HashSet::new());
        };
        let people: HashMap<String, Option<String>> = sqlx::query_as(
            "SELECT m.id, m.line_user_id
             FROM subscriber_settings s
             JOIN members m ON m.id = s.member_id
             WHERE s.enabled = 1 AND m.retired = 0 AND m.can_login = 1
               AND m.id != (SELECT author_id FROM moments WHERE id = ?)",
        )
        .bind(moment_id)
        .fetch_all(&self.db)
        .await?
        .into_iter()
        .collect();
        let message = Message {
            title: format!("{author}が{media_label}を追加しました"),
            body: "タップすると、アルバムが開きます。".into(),
            url: url.to_string(),
            tag: moment_id.to_string(),
        };
        let ids: Vec<String> = people.keys().cloned().collect();
        let reached = self.send_to(&ids, &message).await?;
        Ok(reached.iter().filter_map(|id| people[id].clone()).collect())
    }
}

/// Whether the phone shows what it gets, as far as it has told us.
fn confirms(subscription: &Subscription) -> bool {
    subscription
        .unconfirmed_since
        .is_none_or(|since| Utc::now().timestamp() - since < CONFIRM_WITHIN_SECS)
}

pub fn is_push_service(endpoint: &str) -> bool {
    let Ok(url) = endpoint.parse::<Url>() else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && PUSH_SERVICES.iter().any(|service| {
            host.strip_suffix(service)
                .is_some_and(|before| before.is_empty() || before.ends_with('.'))
        })
}

pub fn are_keys_valid(p256dh: &str, auth: &str) -> bool {
    PhoneKeys::parse(p256dh, auth).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_push_services_are_contacted() {
        for good in [
            "https://web.push.apple.com/QGuQ",
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://wns2-by3p.notify.windows.com/w/?token=abc",
        ] {
            assert!(is_push_service(good), "{good}");
        }
        for bad in [
            "http://web.push.apple.com/a",
            "https://evilpush.apple.com/a",
            "https://push.apple.com.evil.test/a",
            "https://push.apple.com:8443/a",
            "https://evil.test/push.apple.com",
            "https://user@evil.test/",
            "https://127.0.0.1/",
            "not an address",
        ] {
            assert!(!is_push_service(bad), "{bad}");
        }
    }
}
