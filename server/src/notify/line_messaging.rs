use async_trait::async_trait;
use serde_json::json;

use super::{MomentCreatedEvent, Notifier, NotifyTargets};

const LINE_MULTICAST_URL: &str = "https://api.line.me/v2/bot/message/multicast";

pub struct LineMessagingNotifier {
    channel_access_token: String,
    http: reqwest::Client,
}

impl LineMessagingNotifier {
    pub fn new(channel_access_token: String, http: reqwest::Client) -> Self {
        Self {
            channel_access_token,
            http,
        }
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
                .post(LINE_MULTICAST_URL)
                .bearer_auth(&self.channel_access_token)
                .json(&payload)
                .send()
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
            author_name: "レオ・チェン".into(),
            target_label: "ミロ".into(),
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
