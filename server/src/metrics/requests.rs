//! Counts what the album answers.

use std::time::Instant;

use axum::{
    body::Body,
    extract::{MatchedPath, Request},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};
use futures_util::TryStreamExt;

use super::{METRICS, seconds};

const HEALTH: &str = "/healthz";
const MEDIA: &str = "/api/media/{id}";
/// The files of the page, and whatever else somebody asks for.
const OTHER: &str = "other";
const STATUSES: [&str; 4] = ["2xx", "3xx", "4xx", "5xx"];

pub async fn measure(request: Request, next: Next) -> Response {
    // The pattern, never the address: that has ids in it, and those of share links are secret.
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or(OTHER, MatchedPath::as_str)
        .to_string();
    if route == HEALTH {
        return next.run(request).await;
    }
    let method = method_name(request.method());
    let start = Instant::now();
    let mut response = next.run(request).await;
    METRICS
        .request_seconds
        .with_label_values(&[method, &route])
        .observe(seconds(start.elapsed()));
    let ended = status_name(response.status());
    // The others as well, at zero. A counter that is there only from the first error on hides it.
    for status in STATUSES {
        METRICS
            .requests
            .with_label_values(&[method, &route, status])
            .inc_by(u64::from(status == ended));
    }
    if route == MEDIA && response.status().is_success() {
        response = count_bytes(response);
    }
    response
}

/// As they are sent, so a video that is stopped counts as far as it got.
fn count_bytes(response: Response) -> Response {
    let sent = METRICS.media_bytes.with_label_values(&["server"]);
    response.map(|body| {
        Body::from_stream(
            body.into_data_stream()
                .inspect_ok(move |part| sent.inc_by(part.len() as u64)),
        )
    })
}

/// Anybody can make up a method.
fn method_name(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::HEAD => "HEAD",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::OPTIONS => "OPTIONS",
        _ => "OTHER",
    }
}

fn status_name(status: StatusCode) -> &'static str {
    match status.as_u16() / 100 {
        1 | 2 => "2xx",
        3 => "3xx",
        4 => "4xx",
        _ => "5xx",
    }
}
