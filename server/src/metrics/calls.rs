//! Counts the calls to Google, LINE and the others, where they are made.

use std::time::Instant;

use reqwest::{RequestBuilder, Response, StatusCode};

use super::{METRICS, seconds};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// Drive, and the tokens for it.
    Google,
    /// Logins, and asking how the account is.
    Line,
    /// Messages on LINE.
    LineMessage,
    /// The album's own notifications, one for each phone.
    Push,
    Ntfy,
}

/// `not_found` is an ordinary answer to the question whether something is there, and what a push
/// service says about a phone that no longer takes notifications.
pub(super) const RESULTS: [&str; 5] = ["ok", "not_found", "refused", "failed", "no_answer"];

impl Service {
    pub(super) const ALL: [Service; 5] = [
        Service::Google,
        Service::Line,
        Service::LineMessage,
        Service::Push,
        Service::Ntfy,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Service::Google => "google",
            Service::Line => "line",
            Service::LineMessage => "line_message",
            Service::Push => "push",
            Service::Ntfy => "ntfy",
        }
    }
}

fn result_of(answer: &reqwest::Result<Response>) -> &'static str {
    let Ok(answer) = answer else {
        return "no_answer";
    };
    match answer.status() {
        StatusCode::NOT_FOUND | StatusCode::GONE => "not_found",
        // Asks to come back later. That is not about the request.
        StatusCode::TOO_MANY_REQUESTS => "failed",
        status if status.is_client_error() => "refused",
        status if status.is_server_error() => "failed",
        _ => "ok",
    }
}

/// In place of `send`.
pub trait SendTo {
    async fn send_to(self, service: Service) -> reqwest::Result<Response>;
    /// For a whole file. How long that takes says more about its size than about the service.
    async fn send_file_to(self, service: Service) -> reqwest::Result<Response>;
}

impl SendTo for RequestBuilder {
    async fn send_to(self, service: Service) -> reqwest::Result<Response> {
        let start = Instant::now();
        let answer = self.send_file_to(service).await;
        METRICS
            .call_seconds
            .with_label_values(&[service.name()])
            .observe(seconds(start.elapsed()));
        answer
    }

    async fn send_file_to(self, service: Service) -> reqwest::Result<Response> {
        let answer = self.send().await;
        METRICS
            .calls
            .with_label_values(&[service.name(), result_of(&answer)])
            .inc();
        answer
    }
}
