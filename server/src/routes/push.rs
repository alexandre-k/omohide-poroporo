//! Turning on the album's own notifications (see `crate::push`), and signing in the album on an
//! iPhone's home screen (see `crate::auth::pairing`).

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    auth::{
        pairing::{LineProfile, Refused, VALID_FOR},
        session::{
            AuthMember, SESSION_COOKIE_NAME, SessionContext, build_cookie, create_session,
            extend_session, session_id,
        },
    },
    db,
    error::AppError,
    metrics::METRICS,
    push::{NewSubscription, are_keys_valid, is_push_service},
    state::AppState,
};

/// How long a phone that takes notifications stays signed in after each visit. Its owner may
/// look at the notifications for months without opening the album, and logging in again is the
/// hardest part of all this.
const NOTIFIED_SESSION_DAYS: i64 = 180;

#[derive(Debug, Deserialize)]
pub struct SubscribeRequest {
    pub endpoint: String,
    pub keys: SubscriptionKeys,
}

#[derive(Debug, Deserialize)]
pub struct SubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Deserialize)]
pub struct RedeemRequest {
    pub number: String,
}

pub async fn status(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Value>, AppError> {
    let push = &state.notifier.push;
    Ok(Json(json!({
        "key": push.public_key(),
        "receiving": push.reaches(&auth.member.id).await?,
    })))
}

pub async fn subscribe(
    State(state): State<AppState>,
    auth: AuthMember,
    jar: CookieJar,
    Json(req): Json<SubscribeRequest>,
) -> Result<(CookieJar, Json<Value>), AppError> {
    if !is_push_service(&req.endpoint) || !are_keys_valid(&req.keys.p256dh, &req.keys.auth) {
        return Err(AppError::BadRequest("Not a push subscription".into()));
    }
    let session_id =
        session_id(&jar).ok_or_else(|| AppError::Unauthorized("Authentication required".into()))?;
    state
        .notifier
        .push
        .subscribe(NewSubscription {
            session_id: &session_id,
            member_id: &auth.member.id,
            endpoint: &req.endpoint,
            p256dh: &req.keys.p256dh,
            auth: &req.keys.auth,
        })
        .await?;
    let days = NOTIFIED_SESSION_DAYS.max(state.config.session_ttl_days);
    let jar = extend_session(&state, jar, days).await?;
    Ok((jar, Json(json!({ "ok": true }))))
}

pub async fn unsubscribe(
    State(state): State<AppState>,
    _auth: AuthMember,
    jar: CookieJar,
) -> Result<Json<Value>, AppError> {
    if let Some(session_id) = session_id(&jar) {
        state.notifier.push.unsubscribe(&session_id).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

/// Called by the phone when a notification arrives, also while nobody is signed in there. The id
/// is a secret between the two, and all it can do is this.
pub async fn received(
    State(state): State<AppState>,
    Path(subscription_id): Path<String>,
) -> Result<StatusCode, AppError> {
    state.notifier.push.confirm(&subscription_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The number to type into the album on the home screen of the same phone.
pub async fn pairing_number(
    State(state): State<AppState>,
    _auth: AuthMember,
    ctx: SessionContext,
) -> Json<Value> {
    let number = state.pairing.number_for(LineProfile {
        user_id: ctx.session.line_user_id,
        display_name: ctx.session.line_display_name,
        picture_url: ctx.session.line_picture_url,
    });
    Json(json!({ "number": number, "expires_in": VALID_FOR.as_secs() }))
}

pub async fn redeem_number(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(req): Json<RedeemRequest>,
) -> Result<Response, AppError> {
    let profile = state
        .pairing
        .redeem(req.number.trim())
        .inspect_err(|_| METRICS.wrong_code("number"))
        .map_err(|refused| match refused {
            Refused::WrongNumber => AppError::Forbidden(
                "番号が違うか、時間が過ぎています。新しい番号を出してください".into(),
            ),
            Refused::TooManyTries => AppError::TooManyRequests(
                "番号の入力回数が上限に達しました。10分ほどしてからお試しください".into(),
            ),
        })?;
    let member = db::get_member_by_line_id(&state.db, &profile.user_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not linked to a family member".into()))?;
    let token = create_session(
        &state,
        Some(&member.id),
        &profile.user_id,
        &profile.display_name,
        &profile.picture_url,
    )
    .await?;
    METRICS.login("ok");
    let cookie = build_cookie(
        &state.config,
        SESSION_COOKIE_NAME,
        token,
        state.config.session_ttl_days * 86_400,
    );
    Ok((jar.add(cookie), Json(json!({ "ok": true }))).into_response())
}
