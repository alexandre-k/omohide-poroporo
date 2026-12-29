pub mod line_messaging;
pub mod ntfy;

use std::sync::Arc;

use async_trait::async_trait;
use sqlx::SqlitePool;

use crate::{config::Config, push::Push};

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
    /// The album's own notifications. Whoever gets those needs no LINE message.
    pub push: Push,
    pub line_enabled: bool,
    pub ntfy_enabled: bool,
}

impl NotificationDispatcher {
    pub fn from_config(config: &Config, http: reqwest::Client, db: SqlitePool) -> Self {
        let mut notifiers: Vec<Arc<dyn Notifier>> = Vec::new();
        let push = Push::new(
            db,
            http.clone(),
            &config.session_secret,
            &config.frontend_origin,
        );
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
            push,
            line_enabled,
            ntfy_enabled,
        }
    }

    #[cfg(test)]
    pub fn replace_notifiers(&mut self, notifier: Arc<dyn Notifier>) {
        self.notifiers = vec![notifier];
    }

    pub fn spawn_send(self: &Arc<Self>, event: MomentCreatedEvent, mut targets: NotifyTargets) {
        let dispatcher = Arc::clone(self);
        tokio::spawn(async move {
            let reached = dispatcher
                .push
                .announce(&event.moment_id, &event.media_label, &event.deep_link)
                .await;
            targets.line_user_ids.retain(|id| !reached.contains(id));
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
