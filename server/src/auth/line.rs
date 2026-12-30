use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::browser::Browser;
use crate::{
    config::LineConfig,
    error::AppError,
    metrics::{SendTo, Service},
};

type HmacSha256 = Hmac<Sha256>;

const LINE_AUTH_URL: &str = "https://access.line.me/oauth2/v2.1/authorize";
const LINE_TOKEN_URL: &str = "https://api.line.me/oauth2/v2.1/token";
const LINE_ISSUER: &str = "https://access.line.me";

#[derive(Debug, Clone)]
pub struct PkceChallenge {
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
    pub code_challenge: String,
}

#[derive(Debug, Deserialize)]
struct LineTokenResponse {
    id_token: String,
}

#[derive(Debug, Deserialize)]
pub struct LineIdTokenClaims {
    pub iss: String,
    pub sub: String,
    pub aud: String,
    pub exp: i64,
    pub nonce: Option<String>,
    pub name: Option<String>,
    pub picture: Option<String>,
}

/// The state starts with the name of the browser, if there is a way back to it.
pub fn generate_pkce(browser: Option<Browser>) -> PkceChallenge {
    let mut state = random_url_safe(24);
    if let Some(browser) = browser {
        state = format!("{}-{state}", browser.name());
    }
    let nonce = random_url_safe(24);
    let code_verifier = random_url_safe(32);
    let digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(digest);

    PkceChallenge {
        state,
        nonce,
        code_verifier,
        code_challenge,
    }
}

pub fn build_authorize_url(cfg: &LineConfig, pkce: &PkceChallenge) -> String {
    format!(
        "{LINE_AUTH_URL}?response_type=code&client_id={}&redirect_uri={}&state={}&scope=openid%20profile&nonce={}&code_challenge={}&code_challenge_method=S256",
        urlencoding::encode(&cfg.channel_id),
        urlencoding::encode(&cfg.redirect_uri),
        urlencoding::encode(&pkce.state),
        urlencoding::encode(&pkce.nonce),
        urlencoding::encode(&pkce.code_challenge),
    )
}

pub async fn exchange_code_and_verify(
    http: &reqwest::Client,
    cfg: &LineConfig,
    code: &str,
    code_verifier: &str,
    expected_nonce: &str,
) -> Result<LineIdTokenClaims, AppError> {
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", cfg.redirect_uri.as_str()),
        ("client_id", cfg.channel_id.as_str()),
        ("client_secret", cfg.channel_secret.as_str()),
        ("code_verifier", code_verifier),
    ];

    let resp = http
        .post(LINE_TOKEN_URL)
        .form(&form)
        .send_to(Service::Line)
        .await
        .map_err(|e| AppError::External(format!("LINE token request failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::External(format!(
            "LINE token exchange failed ({status}): {body}"
        )));
    }

    let token: LineTokenResponse = resp
        .json()
        .await
        .map_err(|e| AppError::External(format!("Invalid LINE token response: {e}")))?;

    verify_id_token(
        &token.id_token,
        &cfg.channel_id,
        &cfg.channel_secret,
        expected_nonce,
    )
}

pub fn verify_id_token(
    id_token: &str,
    expected_aud: &str,
    channel_secret: &str,
    expected_nonce: &str,
) -> Result<LineIdTokenClaims, AppError> {
    let parts: Vec<&str> = id_token.split('.').collect();
    if parts.len() != 3 {
        return Err(AppError::Unauthorized("Malformed LINE ID token".into()));
    }

    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| AppError::Unauthorized("Invalid LINE ID token signature encoding".into()))?;

    let mut mac = HmacSha256::new_from_slice(channel_secret.as_bytes())
        .map_err(|_| AppError::Internal(anyhow::anyhow!("HMAC init failed")))?;
    mac.update(signing_input.as_bytes());
    mac.verify_slice(&sig_bytes)
        .map_err(|_| AppError::Unauthorized("LINE ID token signature mismatch".into()))?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| AppError::Unauthorized("Invalid LINE ID token payload encoding".into()))?;
    let claims: LineIdTokenClaims = serde_json::from_slice(&payload_bytes)
        .map_err(|_| AppError::Unauthorized("Invalid LINE ID token claims".into()))?;

    if claims.iss != LINE_ISSUER {
        return Err(AppError::Unauthorized(
            "Unexpected LINE ID token issuer".into(),
        ));
    }
    if claims.aud != expected_aud {
        return Err(AppError::Unauthorized(
            "Unexpected LINE ID token audience".into(),
        ));
    }
    if claims.exp < Utc::now().timestamp() {
        return Err(AppError::Unauthorized("LINE ID token expired".into()));
    }
    if claims.nonce.as_deref() != Some(expected_nonce) {
        return Err(AppError::Unauthorized(
            "LINE ID token nonce mismatch".into(),
        ));
    }

    Ok(claims)
}

pub fn random_url_safe(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hs256_jwt(payload: serde_json::Value, secret: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).unwrap());
        let signing_input = format!("{header}.{body}");
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(signing_input.as_bytes());
        let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        format!("{signing_input}.{sig}")
    }

    #[test]
    fn verify_valid_line_id_token() {
        let secret = "test-channel-secret";
        let claims = serde_json::json!({
            "iss": LINE_ISSUER,
            "sub": "U1234567890",
            "aud": "123456",
            "exp": Utc::now().timestamp() + 300,
            "nonce": "nonce-abc",
            "name": "Maya",
        });
        let token = make_hs256_jwt(claims, secret);
        let verified = verify_id_token(&token, "123456", secret, "nonce-abc").unwrap();
        assert_eq!(verified.sub, "U1234567890");
        assert_eq!(verified.name.as_deref(), Some("Maya"));
    }

    #[test]
    fn reject_wrong_nonce() {
        let secret = "test-channel-secret";
        let claims = serde_json::json!({
            "iss": LINE_ISSUER,
            "sub": "U1234567890",
            "aud": "123456",
            "exp": Utc::now().timestamp() + 300,
            "nonce": "wrong",
        });
        let token = make_hs256_jwt(claims, secret);
        assert!(verify_id_token(&token, "123456", secret, "expected").is_err());
    }
}
