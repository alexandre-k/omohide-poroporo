use async_trait::async_trait;

use crate::{
    config::NtfyConfig,
    metrics::{SendTo, Service},
};

use super::{MomentCreatedEvent, Notifier, NotifyTargets};

pub struct NtfyNotifier {
    cfg: NtfyConfig,
    http: reqwest::Client,
}

impl NtfyNotifier {
    pub fn new(cfg: NtfyConfig, http: reqwest::Client) -> Self {
        Self { cfg, http }
    }

    pub fn build_title(event: &MomentCreatedEvent) -> String {
        format!("{}が{}を追加しました", event.author_name, event.media_label)
    }

    pub fn build_body(event: &MomentCreatedEvent) -> String {
        format!("{}: {}", event.target_label, event.caption)
    }
}

#[async_trait]
impl Notifier for NtfyNotifier {
    fn name(&self) -> &'static str {
        "ntfy"
    }

    async fn send(
        &self,
        event: &MomentCreatedEvent,
        targets: &NotifyTargets,
    ) -> anyhow::Result<()> {
        if !targets.send_ntfy {
            return Ok(());
        }

        let url = format!("{}/{}", self.cfg.base_url, self.cfg.topic);
        let tag = if event.is_video {
            "movie_camera"
        } else {
            "camera"
        };

        let mut req = self
            .http
            .post(url)
            .header("Title", Self::build_title(event))
            .header("Click", &event.deep_link)
            .header("Tags", tag)
            .body(Self::build_body(event));

        if let Some(token) = &self.cfg.token {
            req = req.bearer_auth(token);
        }

        let resp = req.send_to(Service::Ntfy).await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("ntfy HTTP {status}: {body}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntfy_formats_title_and_body() {
        let event = MomentCreatedEvent {
            moment_id: "m-2".into(),
            author_name: "はなこ".into(),
            target_label: "そら".into(),
            media_label: "写真".into(),
            is_video: false,
            caption: "お昼寝".into(),
            deep_link: "https://app.example.com/?moment=m-2".into(),
        };
        assert_eq!(
            NtfyNotifier::build_title(&event),
            "はなこが写真を追加しました"
        );
        assert_eq!(NtfyNotifier::build_body(&event), "そら: お昼寝");
    }
}
