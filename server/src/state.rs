use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::Notify;

use crate::{
    auth::{join_limiter::JoinLimiter, pairing::Pairing},
    config::Config,
    notify::NotificationDispatcher,
    routes::shared_media::CleanedVideos,
    storage::StorageProvider,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: SqlitePool,
    pub http: reqwest::Client,
    pub storage: Arc<dyn StorageProvider>,
    pub notifier: Arc<NotificationDispatcher>,
    pub join_limiter: Arc<JoinLimiter>,
    pub pairing: Arc<Pairing>,
    /// Tells the background task that photos were posted, deleted or changed hands.
    pub album_sync: Arc<Notify>,
    /// Tells the background task that reads dates and places that photos were posted.
    pub new_files: Arc<Notify>,
    pub cleaned_videos: Arc<CleanedVideos>,
}
