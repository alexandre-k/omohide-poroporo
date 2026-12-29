pub mod line_messaging;
pub mod ntfy;

use std::sync::Arc;

use async_trait::async_trait;

use crate::config::Config;

#[derive(Debug, Clone)]
pub struct MomentCreatedEvent {
    pub moment_id: String,
    pub author_name: String,
    pub target_label: String,
    pub media_label: String,
    pub is_video: bool,
    pub caption: String,
    pub deep_link: String,
}

#[derive(Debug, Clone)]
pub struct NotifyTargets {
    pub line_user_ids: Vec<String>,
    pub send_ntfy: bool,
}

#[async_trait]
pub trait Notifier: Send + Sync {
    fn name(&self) -> &'static str;
    async fn send(&self, event: &MomentCreatedEvent, targets: &NotifyTargets)
    -> anyhow::Result<()>;
}

pub struct NotificationDispatcher {
    notifiers: Vec<Arc<dyn Notifier>>,
    pub line_enabled: bool,
    pub ntfy_enabled: bool,
}

impl NotificationDispatcher {
    pub fn from_config(config: &Config, http: reqwest::Client) -> Self {
        let mut notifiers: Vec<Arc<dyn Notifier>> = Vec::new();
        let mut line_enabled = false;
        let mut ntfy_enabled = false;

        if let Some(token) = &config.line.messaging_channel_access_token {
            notifiers.push(Arc::new(line_messaging::LineMessagingNotifier::new(
                token.clone(),
                http.clone(),
            )));
            line_enabled = true;
        }

        if let Some(ntfy_cfg) = &config.ntfy {
            notifiers.push(Arc::new(ntfy::NtfyNotifier::new(ntfy_cfg.clone(), http)));
            ntfy_enabled = true;
        }

        Self {
            notifiers,
            line_enabled,
            ntfy_enabled,
        }
    }

    #[cfg(test)]
    pub fn only(notifier: Arc<dyn Notifier>) -> Self {
        Self {
            notifiers: vec![notifier],
            line_enabled: true,
            ntfy_enabled: false,
        }
    }

    pub fn spawn_send(self: &Arc<Self>, event: MomentCreatedEvent, targets: NotifyTargets) {
        let dispatcher = Arc::clone(self);
        tokio::spawn(async move {
            for notifier in &dispatcher.notifiers {
                if let Err(err) = notifier.send(&event, &targets).await {
                    tracing::warn!(
                        notifier = notifier.name(),
                        moment_id = %event.moment_id,
                        error = %err,
                        "notification delivery failed"
                    );
                }
            }
        });
    }
}
