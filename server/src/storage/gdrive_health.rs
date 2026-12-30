//! Whether Google Drive works for the album, and how much room is left.

use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::{error::AppError, metrics::METRICS};

use super::{Quota, StorageCheck, gdrive::GDriveStorage};

/// Longer than the time between two checks for problems, so that a page with the numbers hardly
/// ever waits for Google.
const QUOTA_AGE: Duration = Duration::from_secs(15 * 60);

#[derive(Deserialize)]
struct About {
    #[serde(rename = "storageQuota")]
    quota: AboutQuota,
}

/// In bytes. Drive writes them as text, and leaves the limit out when there is none.
#[derive(Deserialize)]
struct AboutQuota {
    limit: Option<String>,
    usage: Option<String>,
    #[serde(rename = "usageInDriveTrash")]
    trash: Option<String>,
}

impl GDriveStorage {
    pub(super) async fn check_drive(&self) -> StorageCheck {
        match self.free_space().await {
            Ok(free) => StorageCheck::Works { free },
            Err(e) => {
                tracing::warn!(error = %e, "Google Drive does not answer as it should");
                if is_refusal(&e) {
                    StorageCheck::Refused
                } else {
                    StorageCheck::Unreachable
                }
            }
        }
    }

    /// Asked every time: a file is about to be stored, or somebody is to be warned.
    pub(super) async fn free_space(&self) -> Result<Option<u64>, AppError> {
        let quota = self.ask_quota().await?;
        *self.last_quota.lock().await = Some((Instant::now(), quota));
        Ok(quota.free())
    }

    /// What Google said lately. Two pages that open at the same time ask it once.
    pub(super) async fn recent_quota(&self) -> Result<Quota, AppError> {
        let mut last = self.last_quota.lock().await;
        if let Some((asked, quota)) = *last
            && asked.elapsed() < QUOTA_AGE
        {
            return Ok(quota);
        }
        let quota = self.ask_quota().await?;
        *last = Some((Instant::now(), quota));
        Ok(quota)
    }

    async fn ask_quota(&self) -> Result<Quota, AppError> {
        let req = self
            .http
            .get(self.about_url())
            .query(&[("fields", "storageQuota(limit,usage,usageInDriveTrash)")]);
        let invalid = |e: String| AppError::Storage(format!("Invalid Drive about response: {e}"));
        let about: About = self
            .request("about", req)
            .await?
            .ok_or_else(|| invalid("not found".into()))?
            .json()
            .await
            .map_err(|e| invalid(e.to_string()))?;
        let bytes = |text: Option<String>| text.and_then(|t| t.parse::<u64>().ok());
        let quota = Quota {
            limit: bytes(about.quota.limit),
            used: bytes(about.quota.usage).unwrap_or(0),
            trash: bytes(about.quota.trash).unwrap_or(0),
        };
        let figures = &METRICS.drive_bytes;
        figures.set("limit", quota.limit.map(|limit| limit as f64));
        figures.set("used", Some(quota.used as f64));
        figures.set("trash", Some(quota.trash as f64));
        Ok(quota)
    }
}

/// Google answers 400 (the token was revoked or expired) or 401 (the client is gone) when it will
/// never accept this token again. Anything else can pass.
fn is_refusal(e: &AppError) -> bool {
    let AppError::Storage(message) = e else {
        return false;
    };
    ["400", "401"]
        .iter()
        .any(|code| message.starts_with(&format!("Google token refresh HTTP {code}")))
}
