use axum::{extract::FromRequestParts, http::request::Parts};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    config::Config,
    db::{self, MemberRow, SessionRow},
    error::AppError,
    state::AppState,
};

use super::line::random_url_safe;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "omohide_session";
pub const OAUTH_COOKIE_NAME: &str = "omohide_oauth";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthStatePayload {
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
    pub exp: i64,
    /// The share link the login started from, and goes back to.
    #[serde(default)]
    pub share: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionContext {
    pub session: SessionRow,
    pub member: Option<MemberRow>,
}

#[derive(Debug, Clone)]
pub struct AuthMember {
    pub member: MemberRow,
}

pub fn hash_session_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn sign_oauth_payload(secret: &str, payload: &OAuthStatePayload) -> Result<String, AppError> {
    let json = serde_json::to_vec(payload)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("serialize oauth state: {e}")))?;
    let b64 = URL_SAFE_NO_PAD.encode(json);
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| AppError::Internal(anyhow::anyhow!("HMAC init failed")))?;
    mac.update(b64.as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{b64}.{sig}"))
}

pub fn verify_oauth_payload(secret: &str, cookie_val: &str) -> Result<OAuthStatePayload, AppError> {
    let (b64, sig_b64) = cookie_val
        .split_once('.')
        .ok_or_else(|| AppError::Unauthorized("Invalid OAuth state cookie".into()))?;
    let sig = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| AppError::Unauthorized("Invalid OAuth cookie signature".into()))?;
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| AppError::Internal(anyhow::anyhow!("HMAC init failed")))?;
    mac.update(b64.as_bytes());
    mac.verify_slice(&sig)
        .map_err(|_| AppError::Unauthorized("OAuth state signature mismatch".into()))?;
    let bytes = URL_SAFE_NO_PAD
        .decode(b64)
        .map_err(|_| AppError::Unauthorized("Invalid OAuth cookie payload".into()))?;
    let payload: OAuthStatePayload = serde_json::from_slice(&bytes)
        .map_err(|_| AppError::Unauthorized("Malformed OAuth state".into()))?;
    if payload.exp < Utc::now().timestamp() {
        return Err(AppError::Unauthorized("OAuth login session expired".into()));
    }
    Ok(payload)
}

pub fn build_cookie<'a>(
    cfg: &Config,
    name: &'a str,
    value: String,
    max_age_secs: i64,
) -> Cookie<'a> {
    let mut builder = Cookie::build((name, value))
        .path("/")
        .http_only(true)
        .secure(cfg.cookie_secure)
        .same_site(SameSite::Lax)
        .max_age(time::Duration::seconds(max_age_secs));
    if let Some(domain) = &cfg.cookie_domain {
        builder = builder.domain(domain.clone());
    }
    builder.build()
}

pub fn clear_cookie<'a>(cfg: &Config, name: &'a str) -> Cookie<'a> {
    build_cookie(cfg, name, String::new(), 0)
}

pub async fn create_session(
    state: &AppState,
    member_id: Option<&str>,
    line_user_id: &str,
    line_display_name: &str,
    line_picture_url: &str,
) -> Result<String, AppError> {
    let raw_token = random_url_safe(32);
    let id_hash = hash_session_token(&raw_token);
    let now = Utc::now();
    let expires_at = (now + Duration::days(state.config.session_ttl_days)).timestamp();

    sqlx::query(
        "INSERT INTO sessions (id_hash, member_id, line_user_id, line_display_name, line_picture_url, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id_hash)
    .bind(member_id)
    .bind(line_user_id)
    .bind(line_display_name)
    .bind(line_picture_url)
    .bind(expires_at)
    .bind(now.timestamp())
    .execute(&state.db)
    .await?;

    Ok(raw_token)
}

/// The key of the browser's session in the database.
pub fn session_id(jar: &CookieJar) -> Option<String> {
    jar.get(SESSION_COOKIE_NAME)
        .map(|cookie| hash_session_token(cookie.value()))
}

/// Lets a session last `days` from now, unless it already lasts about that long.
pub async fn extend_session(
    state: &AppState,
    jar: CookieJar,
    days: i64,
) -> Result<CookieJar, AppError> {
    let Some(token) = jar.get(SESSION_COOKIE_NAME).map(|c| c.value().to_string()) else {
        return Ok(jar);
    };
    let expires_at = (Utc::now() + Duration::days(days)).timestamp();
    let extended =
        sqlx::query("UPDATE sessions SET expires_at = ? WHERE id_hash = ? AND expires_at < ?")
            .bind(expires_at)
            .bind(hash_session_token(&token))
            // Once a day is enough.
            .bind(expires_at - Duration::days(1).num_seconds())
            .execute(&state.db)
            .await?;
    if extended.rows_affected() == 0 {
        return Ok(jar);
    }
    let cookie = build_cookie(&state.config, SESSION_COOKIE_NAME, token, days * 86_400);
    Ok(jar.add(cookie))
}

pub async fn load_session_from_jar(
    state: &AppState,
    jar: &CookieJar,
) -> Result<Option<SessionContext>, AppError> {
    let Some(cookie) = jar.get(SESSION_COOKIE_NAME) else {
        return Ok(None);
    };
    let id_hash = hash_session_token(cookie.value());
    let now = Utc::now().timestamp();

    let session = sqlx::query_as::<_, SessionRow>(
        "SELECT * FROM sessions WHERE id_hash = ? AND expires_at > ?",
    )
    .bind(id_hash)
    .bind(now)
    .fetch_optional(&state.db)
    .await?;

    let Some(session) = session else {
        return Ok(None);
    };

    let member = match session.member_id.as_deref() {
        Some(member_id) => db::get_member_by_id(&state.db, member_id)
            .await?
            .filter(|m| m.can_login),
        None => None,
    };

    Ok(Some(SessionContext { session, member }))
}

impl FromRequestParts<AppState> for SessionContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::Unauthorized("Invalid cookies".into()))?;
        load_session_from_jar(state, &jar)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Authentication required".into()))
    }
}

impl FromRequestParts<AppState> for AuthMember {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let ctx = SessionContext::from_request_parts(parts, state).await?;
        let member = ctx
            .member
            .ok_or_else(|| AppError::Forbidden("Family invite verification required".into()))?;
        Ok(AuthMember { member })
    }
}
