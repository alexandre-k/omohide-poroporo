use anyhow::Context;
use async_trait::async_trait;
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;

use super::{MomentCreatedEvent, Notifier, NotifyTargets};
use crate::metrics::{SendTo, Service};

const LINE_API: &str = "https://api.line.me";

/// How many messages the account may send this month, and has sent. One per person reached.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyMessages {
    /// None: the plan has no limit.
    pub limit: Option<i64>,
    pub used: i64,
}

/// What LINE said about a message. No answer at all is an error instead.
#[derive(Debug)]
pub enum Delivery {
    Accepted,
    /// Nobody got it.
    Refused(String),
}

/// The access token is wrong or was taken back. Trying again does not help.
#[derive(Debug, thiserror::Error)]
#[error("LINE does not accept the channel access token")]
pub struct TokenRefused;

pub struct LineMessagingNotifier {
    channel_access_token: String,
    http: reqwest::Client,
    base_url: String,
}

impl LineMessagingNotifier {
    pub fn new(channel_access_token: String, http: reqwest::Client) -> Self {
        Self {
            channel_access_token,
            http,
            base_url: LINE_API.to_string(),
        }
    }

    #[cfg(test)]
    pub fn with_base_url(mut self, base_url: &str) -> Self {
        self.base_url = base_url.to_string();
        self
    }

    pub async fn monthly_messages(&self) -> anyhow::Result<MonthlyMessages> {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "lowercase")]
        enum Quota {
            None,
            Limited { value: i64 },
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Consumption {
            total_usage: i64,
        }
        let quota: Quota = self.get_json("/v2/bot/message/quota").await?;
        let consumption: Consumption = self.get_json("/v2/bot/message/quota/consumption").await?;
        Ok(MonthlyMessages {
            limit: match quota {
                Quota::None => None,
                Quota::Limited { value } => Some(value),
            },
            used: consumption.total_usage,
        })
    }

    /// Whether messages reach this person. LINE accepts them for people who have not added the
    /// account as a friend, or blocked it, but delivers nothing.
    pub async fn can_reach(&self, user_id: &str) -> anyhow::Result<bool> {
        let resp = self
            .http
            .get(format!("{}/v2/bot/profile/{user_id}", self.base_url))
            .bearer_auth(&self.channel_access_token)
            .send_to(Service::Line)
            .await
            .map_err(|e| e.without_url())?;
        match resp.status() {
            StatusCode::NOT_FOUND => Ok(false),
            status if status.is_success() => Ok(true),
            status => anyhow::bail!("LINE profile lookup HTTP {status}"),
        }
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> anyhow::Result<T> {
        let resp = self
            .http
            .get(format!("{}{path}", self.base_url))
            .bearer_auth(&self.channel_access_token)
            .send_to(Service::Line)
            .await?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(TokenRefused.into());
        }
        let body = resp.text().await?;
        anyhow::ensure!(
            status.is_success(),
            "LINE Messaging API HTTP {status}: {body}"
        );
        serde_json::from_str(&body).with_context(|| format!("unexpected answer from {path}"))
    }

    /// Sends one text to up to 500 people. For 24 hours LINE accepts a `retry_key` only once, so
    /// after an error the same call can be made again without anybody getting it twice.
    pub async fn multicast_text(
        &self,
        to: &[String],
        text: &str,
        retry_key: &str,
    ) -> anyhow::Result<Delivery> {
        let resp = self
            .http
            .post(format!("{}/v2/bot/message/multicast", self.base_url))
            .bearer_auth(&self.channel_access_token)
            .header("X-Line-Retry-Key", retry_key)
            .json(&json!({ "to": to, "messages": [{ "type": "text", "text": text }] }))
            .send_to(Service::LineMessage)
            .await?;
        let status = resp.status();
        // 409: an earlier call with this key went through.
        if status.is_success() || status == StatusCode::CONFLICT {
            return Ok(Delivery::Accepted);
        }
        let body = resp.text().await.unwrap_or_default();
        let reason = format!("LINE Messaging API HTTP {status}: {body}");
        if status.is_client_error() {
            return Ok(Delivery::Refused(reason));
        }
        anyhow::bail!(reason)
    }

    pub fn build_payload(event: &MomentCreatedEvent, to: &[String]) -> serde_json::Value {
        let text = format!(
            "{}が{}の{}を追加しました\n{}\n{}",
            event.author_name,
            event.target_label,
            event.media_label,
            event.caption,
            event.deep_link
        );
        json!({
            "to": to,
            "messages": [
                {
                    "type": "text",
                    "text": text,
                }
            ]
        })
    }
}

#[async_trait]
impl Notifier for LineMessagingNotifier {
    fn name(&self) -> &'static str {
        "line_messaging"
    }

    async fn send(
        &self,
        event: &MomentCreatedEvent,
        targets: &NotifyTargets,
    ) -> anyhow::Result<()> {
        if targets.line_user_ids.is_empty() {
            return Ok(());
        }

        // LINE multicast accepts up to 500 recipients per request.
        for chunk in targets.line_user_ids.chunks(500) {
            let payload = Self::build_payload(event, chunk);
            let resp = self
                .http
                .post(format!("{}/v2/bot/message/multicast", self.base_url))
                .bearer_auth(&self.channel_access_token)
                .json(&payload)
                .send_to(Service::LineMessage)
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                anyhow::bail!("LINE Messaging API HTTP {status}: {body}");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_payload_contains_recipients_and_link() {
        let event = MomentCreatedEvent {
            moment_id: "m-1".into(),
            author_name: "見本 太郎".into(),
            target_label: "そら".into(),
            media_label: "動画（0:24）".into(),
            is_video: true,
            caption: "うつぶせ遊び".into(),
            deep_link: "https://app.example.com/?moment=m-1".into(),
        };
        let payload = LineMessagingNotifier::build_payload(&event, &["U1".into(), "U2".into()]);
        assert_eq!(payload["to"].as_array().unwrap().len(), 2);
        assert!(
            payload["messages"][0]["text"]
                .as_str()
                .unwrap()
                .contains("https://app.example.com/?moment=m-1")
        );
    }
}
