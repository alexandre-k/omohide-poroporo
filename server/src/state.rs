use std::sync::Arc;

use sqlx::SqlitePool;

use crate::{config::Config, notify::NotificationDispatcher, storage::StorageProvider};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: SqlitePool,
    pub http: reqwest::Client,
    pub storage: Arc<dyn StorageProvider>,
    pub notifier: Arc<NotificationDispatcher>,
}
