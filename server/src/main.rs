mod auth;
mod backup;
mod config;
mod db;
mod details;
mod encryption;
mod error;
mod family;
mod link_ends;
mod metrics;
mod notify;
mod on_this_day;
mod problems;
mod push;
mod reading;
mod routes;
mod search;
mod state;
mod storage;
mod stored_file;
mod without_metadata;

use std::sync::Arc;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use crate::{
    config::Config,
    notify::NotificationDispatcher,
    state::AppState,
    storage::{build_storage, gdrive, spawn_album_sync, spawn_check, spawn_conversion},
};

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("gdrive-auth") {
        return run_gdrive_auth_helper().await;
    }

    let config = Arc::new(Config::from_env()?);
    let pool = db::init_pool(&config.database_url, config.family_members.as_deref()).await?;
    link_ends::at_start(&pool, config.share_link_max_days).await?;
    let http = reqwest::Client::builder()
        .user_agent("omohide-poroporo-server/0.1")
        .build()?;

    let storage = build_storage(&config, http.clone(), pool.clone()).await?;
    let notifier = Arc::new(NotificationDispatcher::from_config(
        &config,
        http.clone(),
        pool.clone(),
    ));

    tracing::info!(
        bind_addr = %config.bind_addr,
        storage_backend = config.storage_backend.as_str(),
        line_messaging = notifier.line_enabled,
        ntfy = notifier.ntfy_enabled,
        "starting omohide-server"
    );

    let app_state = AppState {
        config: Arc::clone(&config),
        db: pool,
        http,
        storage,
        notifier,
        join_limiter: Arc::default(),
        pairing: Arc::default(),
        album_sync: Arc::default(),
        new_files: Arc::default(),
        cleaned_videos: Arc::default(),
    };
    spawn_album_sync(app_state.storage.clone(), app_state.album_sync.clone());
    spawn_conversion(app_state.storage.clone());
    spawn_check(app_state.storage.clone());
    backup::spawn(app_state.clone());
    on_this_day::spawn(app_state.clone());
    problems::spawn(app_state.clone());
    details::spawn(app_state.clone());
    link_ends::spawn(app_state.clone());
    metrics::spawn(app_state.clone()).await;

    let router = routes::build_router(app_state);
    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

/// One-time helper to obtain a Google Drive OAuth refresh token for the personal
/// Google AI Pro owner account using the narrow `drive.file` scope.
async fn run_gdrive_auth_helper() -> Result<()> {
    let client_id = std::env::var("GDRIVE_CLIENT_ID")
        .map_err(|_| anyhow::anyhow!("Set GDRIVE_CLIENT_ID env var"))?;
    let client_secret = std::env::var("GDRIVE_CLIENT_SECRET")
        .map_err(|_| anyhow::anyhow!("Set GDRIVE_CLIENT_SECRET env var"))?;
    let redirect_uri = std::env::var("GDRIVE_REDIRECT_URI")
        .unwrap_or_else(|_| "http://127.0.0.1:8080/oauth/callback".to_string());

    let url = gdrive::build_gdrive_consent_url(&client_id, &redirect_uri);
    println!("Open this URL in your browser and authorize with the Google AI Pro owner account:\n");
    println!("{url}\n");
    println!("Paste the `code` query parameter from the redirect URL and press Enter:");

    let mut code = String::new();
    std::io::stdin().read_line(&mut code)?;
    // Copied from the address bar the code is percent-encoded (4%2F0A...).
    let code = urlencoding::decode(code.trim())?.into_owned();

    let http = reqwest::Client::new();
    let json =
        gdrive::exchange_gdrive_auth_code(&http, &client_id, &client_secret, &redirect_uri, &code)
            .await?;

    if let Some(refresh_token) = json.get("refresh_token").and_then(|v| v.as_str()) {
        println!(
            "\nSave this in the server's settings as GDRIVE_REFRESH_TOKEN:\n{refresh_token}\n"
        );
    } else {
        println!("\nResponse did not include refresh_token:\n{json}");
    }
    Ok(())
}
