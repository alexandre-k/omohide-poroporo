//! Whether Google Drive works for the album, and how much room is left.

use serde::Deserialize;

use crate::error::AppError;

use super::{StorageCheck, gdrive::GDriveStorage};

#[derive(Deserialize)]
struct About {
    #[serde(rename = "storageQuota")]
    quota: Quota,
}

/// In bytes. Drive writes them as text, and leaves the limit out when there is none.
#[derive(Deserialize)]
struct Quota {
    limit: Option<String>,
    usage: Option<String>,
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

    pub(super) async fn free_space(&self) -> Result<Option<u64>, AppError> {
        let req = self
            .http
            .get(self.about_url())
            .query(&[("fields", "storageQuota(limit,usage)")]);
        let invalid = |e: String| AppError::Storage(format!("Invalid Drive about response: {e}"));
        let about: About = self
            .request("about", req)
            .await?
            .ok_or_else(|| invalid("not found".into()))?
            .json()
            .await
            .map_err(|e| invalid(e.to_string()))?;
        let bytes = |text: Option<String>| text.and_then(|t| t.parse::<u64>().ok());
        let used = bytes(about.quota.usage).unwrap_or(0);
        Ok(bytes(about.quota.limit).map(|limit| limit.saturating_sub(used)))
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
