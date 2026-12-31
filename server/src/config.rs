use std::{env, sync::Arc};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::{encryption::Keyring, storage::gdrive_viewer::ViewerKey};

/// How long a share link lives at most. Also what counts when the setting cannot be used: the
/// album stays up, and no link lives longer than its owner may have meant.
const SHARE_LINK_DAYS: i64 = 1;
const SHARE_LINK_DAYS_LIMIT: i64 = 365;

/// Printed in this public repository as the example until the family became a setting.
const PUBLISHED_INVITE_CODE: &str = "CHEN-2026";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageBackendKind {
    GDrive,
    S3,
}

impl StorageBackendKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            StorageBackendKind::GDrive => "gdrive",
            StorageBackendKind::S3 => "s3",
        }
    }

    pub fn from_env_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "gdrive" | "google_drive" | "google-drive" => Ok(StorageBackendKind::GDrive),
            "s3" | "aws_s3" | "aws-s3" => Ok(StorageBackendKind::S3),
            other => bail!("Invalid STORAGE_BACKEND '{other}'. Expected 'gdrive' or 's3'."),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LineConfig {
    pub channel_id: String,
    pub channel_secret: String,
    pub redirect_uri: String,
    pub messaging_channel_access_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GDriveConfig {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub root_folder_id: String,
    /// Opens encrypted files, and encrypts new ones once an owner turns that on.
    pub encryption_keys: Option<Arc<Keyring>>,
    /// A second account that can only look, for devices that load from Drive themselves.
    pub viewer_key: Option<ViewerKey>,
}

#[derive(Debug, Clone)]
pub struct S3Config {
    pub bucket: String,
    pub region: String,
    pub endpoint_url: Option<String>,
    pub force_path_style: bool,
    pub prefix: String,
    pub presign_ttl_secs: u64,
}

#[derive(Debug, Clone)]
pub struct NtfyConfig {
    pub base_url: String,
    pub topic: String,
    pub token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub database_url: String,
    pub frontend_origin: String,
    pub api_base_url: String,
    pub cookie_domain: Option<String>,
    pub cookie_secure: bool,
    pub session_secret: String,
    pub session_ttl_days: i64,
    /// The longest a share link lives, in days of 24 hours.
    pub share_link_max_days: i64,
    pub family_name: String,
    /// Where the family was listed before the album kept it. See `db::prepare_family`.
    pub family_members: Option<String>,
    pub family_invite_code_hash: String,
    pub storage_backend: StorageBackendKind,
    pub line: LineConfig,
    pub gdrive: Option<GDriveConfig>,
    pub s3: Option<S3Config>,
    pub ntfy: Option<NtfyConfig>,
    /// Built web UI to serve next to the API. Unset: API only (UI on a CDN).
    pub static_dir: Option<String>,
    /// Where Prometheus reads the metrics, without a login. Unset: nowhere.
    pub metrics_addr: Option<String>,
    /// The image's tag, for the metrics.
    pub version: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let bind_addr = env_or("BIND_ADDR", "0.0.0.0:8080");
        let database_url = env_or("DATABASE_URL", "sqlite:///data/omohide.db?mode=rwc");
        let frontend_origin = env_or("FRONTEND_ORIGIN", "http://localhost:3000")
            .trim_end_matches('/')
            .to_string();
        let static_dir = opt_env("STATIC_DIR");
        let api_base_url = api_base_url(
            opt_env("API_BASE_URL"),
            static_dir.is_some(),
            &frontend_origin,
        );
        let cookie_domain = opt_env("COOKIE_DOMAIN");
        let cookie_secure = env_bool("COOKIE_SECURE", frontend_origin.starts_with("https://"));
        let session_secret = opt_env("SESSION_SECRET")
            .context("SESSION_SECRET is required (use a long random string)")?;
        let session_ttl_days = env_or("SESSION_TTL_DAYS", "30")
            .parse::<i64>()
            .context("SESSION_TTL_DAYS must be an integer")?;
        let share_link_max_days = share_link_max_days(opt_env("SHARE_LINK_MAX_DAYS"));

        let family_name = env_or("FAMILY_NAME", "わが家");
        let family_members = opt_env("FAMILY_MEMBERS");
        let family_invite_code_hash = resolve_invite_code_hash(
            opt_env("FAMILY_INVITE_CODE_HASH"),
            opt_env("FAMILY_INVITE_CODE"),
        )?;

        let storage_backend =
            StorageBackendKind::from_env_str(&env_or("STORAGE_BACKEND", "gdrive"))?;

        let line = LineConfig {
            channel_id: opt_env("LINE_CHANNEL_ID").context("LINE_CHANNEL_ID is required")?,
            channel_secret: opt_env("LINE_CHANNEL_SECRET")
                .context("LINE_CHANNEL_SECRET is required")?,
            redirect_uri: env_or(
                "LINE_REDIRECT_URI",
                &format!("{api_base_url}/api/auth/line/callback"),
            ),
            messaging_channel_access_token: opt_env("LINE_MESSAGING_CHANNEL_ACCESS_TOKEN"),
        };

        let gdrive = match storage_backend {
            StorageBackendKind::GDrive => Some(GDriveConfig {
                client_id: opt_env("GDRIVE_CLIENT_ID")
                    .context("GDRIVE_CLIENT_ID is required when STORAGE_BACKEND=gdrive")?,
                client_secret: opt_env("GDRIVE_CLIENT_SECRET")
                    .context("GDRIVE_CLIENT_SECRET is required when STORAGE_BACKEND=gdrive")?,
                refresh_token: opt_env("GDRIVE_REFRESH_TOKEN")
                    .context("GDRIVE_REFRESH_TOKEN is required when STORAGE_BACKEND=gdrive")?,
                root_folder_id: env_or("GDRIVE_ROOT_FOLDER_ID", "root"),
                encryption_keys: opt_env("DRIVE_ENCRYPTION_KEY")
                    .map(|keys| Keyring::parse(&keys).map(Arc::new))
                    .transpose()
                    .context("DRIVE_ENCRYPTION_KEY cannot be used")?,
                viewer_key: opt_env("GDRIVE_VIEWER_KEY")
                    .map(|key| ViewerKey::parse(&key))
                    .transpose()
                    .context("GDRIVE_VIEWER_KEY cannot be used")?,
            }),
            StorageBackendKind::S3 => None,
        };

        let s3 = match storage_backend {
            StorageBackendKind::S3 => Some(S3Config {
                bucket: opt_env("S3_BUCKET")
                    .context("S3_BUCKET is required when STORAGE_BACKEND=s3")?,
                region: env_or("S3_REGION", "ap-northeast-1"),
                endpoint_url: opt_env("S3_ENDPOINT_URL"),
                force_path_style: env_bool("S3_FORCE_PATH_STYLE", false),
                prefix: env_or("S3_PREFIX", "omohide-poroporo")
                    .trim_matches('/')
                    .to_string(),
                presign_ttl_secs: env_or("S3_PRESIGN_TTL_SECS", "900")
                    .parse::<u64>()
                    .context("S3_PRESIGN_TTL_SECS must be a positive integer")?,
            }),
            StorageBackendKind::GDrive => None,
        };

        let ntfy = match (opt_env("NTFY_BASE_URL"), opt_env("NTFY_TOPIC")) {
            (Some(base_url), Some(topic)) => Some(NtfyConfig {
                base_url: base_url.trim_end_matches('/').to_string(),
                topic: topic.trim_matches('/').to_string(),
                token: opt_env("NTFY_TOKEN"),
            }),
            _ => None,
        };

        Ok(Self {
            bind_addr,
            database_url,
            frontend_origin,
            api_base_url,
            cookie_domain,
            cookie_secure,
            session_secret,
            session_ttl_days,
            share_link_max_days,
            family_name,
            family_members,
            family_invite_code_hash,
            storage_backend,
            line,
            gdrive,
            s3,
            ntfy,
            static_dir,
            metrics_addr: opt_env("METRICS_ADDR"),
            version: env_or("ALBUM_VERSION", "unknown"),
        })
    }
}

/// Where browsers reach the API. A server that serves the web UI as well has one address for both.
fn api_base_url(setting: Option<String>, serves_ui: bool, frontend_origin: &str) -> String {
    let url = match setting {
        Some(url) => url,
        None if serves_ui => frontend_origin.to_string(),
        None => "http://localhost:8080".to_string(),
    };
    url.trim_end_matches('/').to_string()
}

fn share_link_max_days(setting: Option<String>) -> i64 {
    let Some(setting) = setting else {
        return SHARE_LINK_DAYS;
    };
    match setting.parse() {
        Ok(days) if (1..=SHARE_LINK_DAYS_LIMIT).contains(&days) => days,
        _ => {
            tracing::warn!(
                "SHARE_LINK_MAX_DAYS is '{setting}', not a whole number from 1 to \
                 {SHARE_LINK_DAYS_LIMIT}: share links end after {SHARE_LINK_DAYS} day"
            );
            SHARE_LINK_DAYS
        }
    }
}

fn resolve_invite_code_hash(hash: Option<String>, code: Option<String>) -> Result<String> {
    let resolved = match (hash, code) {
        (Some(hash), _) => hash.to_ascii_lowercase(),
        (None, Some(code)) => hash_invite_code(&code),
        (None, None) => bail!("FAMILY_INVITE_CODE is required"),
    };
    if resolved == hash_invite_code(PUBLISHED_INVITE_CODE) {
        bail!("FAMILY_INVITE_CODE is the example from the public repository; choose your own");
    }
    Ok(resolved)
}

pub fn hash_invite_code(code: &str) -> String {
    let normalized = code.trim().to_ascii_uppercase();
    let digest = Sha256::digest(normalized.as_bytes());
    hex::encode(digest)
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn opt_env(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_bool(key: &str, default: bool) -> bool {
    match opt_env(key).as_deref() {
        Some("1") | Some("true") | Some("TRUE") | Some("yes") => true,
        Some("0") | Some("false") | Some("FALSE") | Some("no") => false,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_backend_parsing() {
        assert_eq!(
            StorageBackendKind::from_env_str("gdrive").unwrap(),
            StorageBackendKind::GDrive
        );
        assert_eq!(
            StorageBackendKind::from_env_str("S3").unwrap(),
            StorageBackendKind::S3
        );
        assert!(StorageBackendKind::from_env_str("dropbox").is_err());
    }

    #[test]
    fn one_address_is_enough_when_the_server_has_the_ui() {
        let site = "https://album.example.com";
        assert_eq!(api_base_url(None, true, site), site);
        assert_eq!(api_base_url(None, false, site), "http://localhost:8080");
        let own = Some("https://api.example.com/".to_string());
        assert_eq!(api_base_url(own, true, site), "https://api.example.com");
    }

    #[test]
    fn share_links_live_a_day_unless_the_setting_makes_sense() {
        let days = |s: &str| share_link_max_days(Some(s.to_string()));
        assert_eq!(share_link_max_days(None), 1);
        assert_eq!([days("1"), days("3"), days("365")], [1, 3, 365]);
        for wrong in ["0", "-1", "366", "0.5", "1 day", "99999999999999999999"] {
            assert_eq!(days(wrong), 1, "{wrong}");
        }
    }

    #[test]
    fn invite_code_hash_is_case_and_whitespace_insensitive() {
        assert_eq!(
            hash_invite_code(" sample-code "),
            hash_invite_code("SAMPLE-CODE")
        );
    }

    #[test]
    fn invite_code_must_be_set_and_not_the_published_example() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            resolve_invite_code_hash(None, some("sample-code")).unwrap(),
            hash_invite_code("sample-code")
        );
        assert!(resolve_invite_code_hash(None, None).is_err());
        assert!(resolve_invite_code_hash(None, some("chen-2026")).is_err());
        let published = hash_invite_code(PUBLISHED_INVITE_CODE).to_uppercase();
        assert!(resolve_invite_code_hash(Some(published), None).is_err());
    }
}
