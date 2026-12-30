//! Figures about how the album is doing, for a Prometheus of one's own (docs/self-hosting.md).
//!
//! They are counted all the time, which costs next to nothing, and can be read only when
//! `METRICS_ADDR` is set. Then they are at an address of their own, never at the album's: they
//! need no login there, so that address must not be reachable from outside.
//!
//! Nothing private is in them. A label takes one of a few words that stand in this program, such
//! as the pattern of an address in place of the address. No names, ids, captions or places.
//!
//! Reading them only prints what is known. `album` looks at the database for them once a minute.

mod album;
mod calls;
mod requests;

use std::{sync::LazyLock, time::Duration};

use axum::{Router, extract::State, http::header, response::IntoResponse, routing::get};
use chrono::Utc;
use prometheus::{
    GaugeVec, HistogramOpts, HistogramVec, IntCounterVec, Opts, Registry, TextEncoder,
};

use crate::state::AppState;
#[cfg(test)]
pub use album::refresh;
pub use calls::{SendTo, Service};
pub use requests::measure;

pub static METRICS: LazyLock<Metrics> = LazyLock::new(Metrics::new);

/// Up to what somebody who waits for a page puts up with.
const REQUEST_SECONDS: [f64; 8] = [0.01, 0.05, 0.1, 0.3, 1.0, 3.0, 10.0, 30.0];
const CALL_SECONDS: [f64; 7] = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0, 60.0];

/// A figure that is left out until it is known. Zero would look like an answer.
pub struct Known(GaugeVec);

impl Known {
    pub fn set(&self, value: Option<f64>) {
        match value {
            Some(value) => self.0.with_label_values::<&str>(&[]).set(value),
            None => self.0.reset(),
        }
    }

    pub fn set_now(&self) {
        self.set(Some(Utc::now().timestamp() as f64));
    }
}

/// The same for a figure with a label.
pub struct KnownByKind(GaugeVec);

impl KnownByKind {
    pub fn set(&self, kind: &str, value: Option<f64>) {
        match value {
            Some(value) => self.0.with_label_values(&[kind]).set(value),
            None => {
                // An error only says that it was not there.
                let _ = self.0.remove_label_values(&[kind]);
            }
        }
    }
}

pub struct Metrics {
    registry: Registry,

    requests: IntCounterVec,
    request_seconds: HistogramVec,
    media_bytes: IntCounterVec,
    calls: IntCounterVec,
    call_seconds: HistogramVec,
    uploads: IntCounterVec,
    logins: IntCounterVec,
    wrong_codes: IntCounterVec,

    pub problems: KnownByKind,
    pub problems_checked: Known,
    pub backup_newest: Known,
    pub drive_bytes: KnownByKind,
    pub line_messages: KnownByKind,
    disk_bytes: KnownByKind,
    database_bytes: Known,
    posts: KnownByKind,
    posts_bytes: Known,
    people: Known,
    encryption_on: Known,
    encrypted: KnownByKind,
    encryption_checked: Known,
    encryption_faults: Known,
    refreshed: Known,
    started: Known,
    build: GaugeVec,
}

impl Metrics {
    fn new() -> Self {
        let registry = Registry::new();
        let counter = |name: &str, help: &str, labels: &[&str]| {
            let counter = IntCounterVec::new(Opts::new(name, help), labels).expect("valid name");
            registry.register(Box::new(counter.clone())).expect("new");
            counter
        };
        let gauge = |name: &str, help: &str, labels: &[&str]| {
            let gauge = GaugeVec::new(Opts::new(name, help), labels).expect("valid name");
            registry.register(Box::new(gauge.clone())).expect("new");
            gauge
        };
        let seconds = |name: &str, help: &str, labels: &[&str], steps: &[f64]| {
            let opts = HistogramOpts::new(name, help).buckets(steps.to_vec());
            let histogram = HistogramVec::new(opts, labels).expect("valid name");
            registry.register(Box::new(histogram.clone())).expect("new");
            histogram
        };
        let known = |name: &str, help: &str| Known(gauge(name, help, &[]));
        let by_kind =
            |name: &str, help: &str, label: &str| KnownByKind(gauge(name, help, &[label]));

        let metrics = Self {
            requests: counter(
                "omohide_http_requests_total",
                "Requests that were answered, by the pattern of the address. Health checks are left out.",
                &["method", "route", "status"],
            ),
            request_seconds: seconds(
                "omohide_http_request_duration_seconds",
                "Time until an answer began. For a file that is sent to the album, that includes the sending.",
                &["method", "route"],
                &REQUEST_SECONDS,
            ),
            media_bytes: counter(
                "omohide_media_bytes_total",
                "Bytes of photos and videos: sent through this server, or the size of files that \
                 devices were let load from Google Drive (a video that was stopped counts whole).",
                &["via"],
            ),
            calls: counter(
                "omohide_calls_total",
                "Calls to other services, by how they ended.",
                &["service", "result"],
            ),
            call_seconds: seconds(
                "omohide_call_duration_seconds",
                "Time until another service answered. Sending whole files is left out.",
                &["service"],
                &CALL_SECONDS,
            ),
            uploads: counter(
                "omohide_uploads_total",
                "Photos and videos that were started, posted, or refused or lost on the way. One \
                 that is tried again can fail more than once.",
                &["media", "stage"],
            ),
            logins: counter(
                "omohide_logins_total",
                "Logins, by how they ended.",
                &["result"],
            ),
            wrong_codes: counter(
                "omohide_wrong_codes_total",
                "Wrong invite codes, and wrong numbers for the album on a home screen.",
                &["kind"],
            ),
            problems: by_kind(
                "omohide_problem",
                "1 while the album tells its owners about this problem.",
                "problem",
            ),
            problems_checked: known(
                "omohide_problems_checked_timestamp_seconds",
                "When the album last looked for problems, or started.",
            ),
            backup_newest: known(
                "omohide_backup_newest_timestamp_seconds",
                "Start of the day that the newest stored copy of the database is for.",
            ),
            drive_bytes: by_kind(
                "omohide_drive_bytes",
                "The whole Google account, which other things use as well. No limit: it is left out.",
                "kind",
            ),
            line_messages: by_kind(
                "omohide_line_messages",
                "LINE messages this month, and how many the plan allows. No limit: it is left out.",
                "kind",
            ),
            disk_bytes: by_kind("omohide_disk_bytes", "The disk with the database.", "kind"),
            database_bytes: known(
                "omohide_database_bytes",
                "The database, with what is not yet merged into it.",
            ),
            posts: by_kind("omohide_posts", "Photos and videos in the album.", "media"),
            posts_bytes: known(
                "omohide_posts_bytes",
                "Size of the original photos and videos, as the phones announced it.",
            ),
            people: known("omohide_people", "People who have joined the album."),
            encryption_on: known(
                "omohide_encryption_enabled",
                "1 when photos and videos are encrypted in Google Drive.",
            ),
            encrypted: by_kind(
                "omohide_encryption_files",
                "Photos and videos that are encrypted, and those not yet as the setting wants them.",
                "state",
            ),
            encryption_checked: known(
                "omohide_encryption_check_timestamp_seconds",
                "When the last check of the encryption finished.",
            ),
            encryption_faults: known(
                "omohide_encryption_check_faults",
                "What that check found wrong: files, the keys and the copy of the database.",
            ),
            refreshed: known(
                "omohide_refreshed_timestamp_seconds",
                "When the figures from the database were last read.",
            ),
            started: known(
                "omohide_started_timestamp_seconds",
                "When the server started.",
            ),
            build: gauge("omohide_build_info", "The version that runs.", &["version"]),
            registry,
        };
        metrics.start_at_zero();
        metrics
    }

    /// So that the first of each is seen as one more, and not as a figure that was not there.
    fn start_at_zero(&self) {
        for via in ["server", "drive"] {
            self.media_bytes.with_label_values(&[via]);
        }
        for media in ["photo", "video"] {
            for stage in ["started", "posted", "failed"] {
                self.uploads.with_label_values(&[media, stage]);
            }
        }
        for result in ["ok", "cancelled", "other_browser", "failed"] {
            self.logins.with_label_values(&[result]);
        }
        for kind in ["invite", "number"] {
            self.wrong_codes.with_label_values(&[kind]);
        }
        for service in Service::ALL {
            for result in calls::RESULTS {
                self.calls.with_label_values(&[service.name(), result]);
            }
        }
    }

    pub fn upload(&self, media_type: &str, stage: &'static str) {
        let media = if media_type == "video" {
            "video"
        } else {
            "photo"
        };
        self.uploads.with_label_values(&[media, stage]).inc();
    }

    pub fn login(&self, result: &'static str) {
        self.logins.with_label_values(&[result]).inc();
    }

    pub fn wrong_code(&self, kind: &'static str) {
        self.wrong_codes.with_label_values(&[kind]).inc();
    }

    /// A device was told where in Drive a file is and what opens it.
    pub fn given_to_drive(&self, size: u64) {
        self.media_bytes.with_label_values(&["drive"]).inc_by(size);
    }

    pub fn text(&self) -> prometheus::Result<String> {
        TextEncoder::new().encode_to_string(&self.registry.gather())
    }
}

/// Opens the address, if there is one. Whatever goes wrong here, the album runs on.
pub async fn spawn(state: AppState) {
    let Some(addr) = state.config.metrics_addr.clone() else {
        return;
    };
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(e) => {
            tracing::error!(addr, error = %e, "METRICS_ADDR cannot be used, so there are no metrics");
            return;
        }
    };
    tracing::info!(addr, "metrics are at /metrics");
    METRICS.started.set_now();
    METRICS.problems_checked.set_now();
    METRICS
        .build
        .with_label_values(&[&state.config.version])
        .set(1.0);
    tokio::spawn(album::keep_fresh(state));
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, router(&METRICS)).await {
            tracing::error!(error = %e, "the metrics stopped");
        }
    });
}

pub fn router(metrics: &'static Metrics) -> Router {
    Router::new()
        .route("/metrics", get(show))
        .with_state(metrics)
}

async fn show(State(metrics): State<&'static Metrics>) -> impl IntoResponse {
    let text = metrics.text().map_err(|e| {
        tracing::error!(error = %e, "could not print the metrics");
        axum::http::StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok::<_, axum::http::StatusCode>(([(header::CONTENT_TYPE, prometheus::TEXT_FORMAT)], text))
}

fn seconds(time: Duration) -> f64 {
    time.as_secs_f64()
}

#[cfg(test)]
mod tests {
    use prometheus::core::Collector;

    use super::*;

    #[test]
    fn what_is_not_known_is_left_out() {
        let gauge = |labels: &[&str]| GaugeVec::new(Opts::new("test", "test"), labels).unwrap();
        let known = Known(gauge(&[]));
        let by_kind = KnownByKind(gauge(&["kind"]));
        let shown =
            || known.0.collect()[0].get_metric().len() + by_kind.0.collect()[0].get_metric().len();
        assert_eq!(shown(), 0);
        known.set(Some(0.0));
        by_kind.set("a", Some(0.0));
        assert_eq!(shown(), 2);
        known.set(None);
        by_kind.set("a", None);
        by_kind.set("never there", None);
        assert_eq!(shown(), 0);
    }
}
