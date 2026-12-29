//! A small in-process fake of the LINE Messaging API endpoints the server calls.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::notify::line_messaging::LineMessagingNotifier;

const MONTHLY_LIMIT: i64 = 200;

#[derive(Default)]
pub struct FakeLine {
    pub used: i64,
    /// (retry key, recipients, text) of every message that was accepted.
    pub sent: Vec<(String, Vec<String>, String)>,
    /// Accepts the message, but the answer gets lost.
    pub lose_answer: bool,
    /// Answers every message with this.
    pub refuse: Option<StatusCode>,
    /// The access token does not count any more.
    pub token_revoked: bool,
    /// People who have not added the account as a friend, or blocked it.
    pub not_friends: Vec<String>,
}

pub type Line = Arc<Mutex<FakeLine>>;

async fn multicast(
    State(line): State<Line>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let mut line = line.lock().unwrap();
    if let Some(status) = line.refuse {
        return (status, Json(json!({ "message": "no" })));
    }
    let key = headers["x-line-retry-key"].to_str().unwrap().to_string();
    if line.sent.iter().any(|(k, _, _)| *k == key) {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "message": "accepted before" })),
        );
    }
    let to: Vec<String> = serde_json::from_value(body["to"].clone()).unwrap();
    if line.used + to.len() as i64 > MONTHLY_LIMIT {
        let message = json!({ "message": "You have reached your monthly limit." });
        return (StatusCode::TOO_MANY_REQUESTS, Json(message));
    }
    let text = body["messages"][0]["text"].as_str().unwrap().to_string();
    line.used += to.len() as i64;
    line.sent.push((key, to, text));
    if line.lose_answer {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({})));
    }
    (StatusCode::OK, Json(json!({})))
}

async fn check_token(State(line): State<Line>, req: Request, next: Next) -> Response {
    if line.lock().unwrap().token_revoked {
        let message = json!({ "message": "Authentication failed" });
        return (StatusCode::UNAUTHORIZED, Json(message)).into_response();
    }
    next.run(req).await
}

pub async fn fake_line() -> (Line, LineMessagingNotifier) {
    let line = Line::default();
    let router = Router::new()
        .route("/v2/bot/message/multicast", post(multicast))
        .route(
            "/v2/bot/message/quota",
            get(|| async { Json(json!({ "type": "limited", "value": MONTHLY_LIMIT })) }),
        )
        .route(
            "/v2/bot/message/quota/consumption",
            get(|State(line): State<Line>| async move {
                Json(json!({ "totalUsage": line.lock().unwrap().used }))
            }),
        )
        .route(
            "/v2/bot/profile/{id}",
            get(
                |State(line): State<Line>, Path(id): Path<String>| async move {
                    if line.lock().unwrap().not_friends.contains(&id) {
                        return (
                            StatusCode::NOT_FOUND,
                            Json(json!({ "message": "Not found" })),
                        );
                    }
                    (StatusCode::OK, Json(json!({ "userId": id })))
                },
            ),
        )
        .layer(from_fn_with_state(line.clone(), check_token))
        .with_state(line.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let client = LineMessagingNotifier::new("token".into(), http).with_base_url(&base);
    (line, client)
}
