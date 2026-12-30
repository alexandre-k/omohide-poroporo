//! What the server tells browsers about its answers: that a post is a picture or a film and
//! nothing else, and what the album's page may load and run.

use std::path::Path;

use axum::{
    Router,
    http::{HeaderName, HeaderValue, header},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::config::{Config, StorageBackendKind};

/// The type to show a post with. Its sender named it, so only what is a picture or a film counts.
/// Anything else is a file to save.
pub fn shown_type(mime: &str) -> &str {
    let essence = mime.split(';').next().unwrap_or_default().trim();
    let is_known = essence.split_once('/').is_some_and(|(kind, name)| {
        let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-');
        (kind.eq_ignore_ascii_case("image") || kind.eq_ignore_ascii_case("video"))
            && !name.is_empty()
            && name.chars().all(is_word)
            // Drawings in XML are documents, with links and scripts.
            && !name.to_ascii_lowercase().contains("xml")
    });
    match is_known {
        true => essence,
        false => "application/octet-stream",
    }
}

/// For an answer that holds a post, whatever the storage service calls it.
pub fn name_type(response: &mut Response) {
    let headers = response.headers_mut();
    if let Some(mime) = headers.get(header::CONTENT_TYPE) {
        let shown = HeaderValue::from_str(shown_type(mime.to_str().unwrap_or_default()));
        headers.insert(header::CONTENT_TYPE, shown.expect("plain ASCII"));
    }
}

/// On every answer.
pub fn with_headers<S: Clone + Send + Sync + 'static>(
    mut router: Router<S>,
    config: &Config,
) -> Router<S> {
    let mut headers = vec![
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        // The address of a share link is nobody else's business (index.html says it, too).
        ("referrer-policy", "same-origin"),
    ];
    if config.cookie_secure {
        // Logins only work over HTTPS then, so there is no reason to ever come without it.
        headers.push(("strict-transport-security", "max-age=31536000"));
    }
    for (name, value) in headers {
        router = router.layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        ));
    }
    router
}

/// What the page in `dir` may load and run. Its letters come from Google, and portraits from LINE.
pub fn page_policy(config: &Config, dir: &str) -> HeaderValue {
    let page = std::fs::read_to_string(Path::new(dir).join("index.html")).unwrap_or_default();
    let own_scripts: String = inline_scripts(&page)
        .map(|script| format!(" 'sha256-{}'", STANDARD.encode(Sha256::digest(script))))
        .collect();
    let api = &config.api_base_url;
    let storage = match config.storage_backend {
        StorageBackendKind::GDrive => "https://www.googleapis.com",
        // Any address: a bucket can be with many services.
        StorageBackendKind::S3 => "https:",
    };
    let policy = [
        "default-src 'self'".to_string(),
        format!("script-src 'self'{own_scripts}"),
        "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com".into(),
        "font-src 'self' https://fonts.gstatic.com".into(),
        format!("img-src 'self' {api} https: data: blob:"),
        format!("media-src 'self' {api} https: blob:"),
        format!("connect-src 'self' {api} {storage}"),
        "object-src 'none'".into(),
        "base-uri 'none'".into(),
        "form-action 'self'".into(),
        "frame-ancestors 'none'".into(),
    ];
    HeaderValue::from_str(&policy.join("; ")).expect("API_BASE_URL must be a plain address")
}

/// Scripts that stand in the page itself. A browser runs them only when it is told their hash.
fn inline_scripts(page: &str) -> impl Iterator<Item = &str> {
    page.split("<script>")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once("</script>")?.0))
}
