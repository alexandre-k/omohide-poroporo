use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::{
    auth::{
        browser::Browser,
        line::{build_authorize_url, exchange_code_and_verify, generate_pkce},
        session::{
            OAUTH_COOKIE_NAME, OAuthStatePayload, SESSION_COOKIE_NAME, SessionContext,
            build_cookie, clear_cookie, create_session, extend_session, hash_session_token,
            load_session_from_jar, sign_oauth_payload, verify_oauth_payload,
        },
    },
    config::hash_invite_code,
    db::{self, Claim},
    error::AppError,
    metrics::METRICS,
    state::AppState,
};

use super::family::tidy_names;

#[derive(Debug, Deserialize)]
pub struct LineStartQuery {
    pub share: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LineCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
    /// Another browser passed the answer on to this one, so it is not passed on again.
    pub passed_on: Option<String>,
}

impl LineCallbackQuery {
    /// The page that opens LINE's answer in the browser the login started in. That one checks it
    /// like any other. The answer stands behind the `#`, which no server gets to see.
    fn way_back(&self, origin: &str) -> Option<String> {
        let state = self.state.as_deref()?;
        let browser = Browser::from_login_state(state).filter(|_| self.passed_on.is_none())?;
        let (kind, value) = match (&self.error, &self.code) {
            (Some(error), _) => ("error", error),
            (None, code) => ("code", code.as_ref()?),
        };
        Some(format!(
            "{origin}/?return_to={}#{kind}={}&state={}",
            browser.name(),
            urlencoding::encode(value),
            urlencoding::encode(state),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct JoinRequest {
    pub invite_code: String,
    pub member_id: String,
}

#[derive(Debug, Deserialize)]
pub struct JoinOptionsRequest {
    pub invite_code: String,
}

#[derive(Debug, Deserialize)]
pub struct FoundRequest {
    pub invite_code: String,
    pub short_name: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub reading: String,
}

#[derive(Debug, Serialize)]
pub struct JoinOptionsResponse {
    pub family_name: String,
    /// Nobody has started this album yet: whoever has the code becomes its first owner.
    pub is_new: bool,
    pub members: Vec<JoinOptionDto>,
}

#[derive(Debug, Serialize)]
pub struct JoinOptionDto {
    pub id: String,
    pub short_name: String,
    pub full_name: String,
    /// Another LINE account already joined as this person.
    pub taken: bool,
}

#[derive(Debug, Serialize)]
pub struct AuthMeResponse {
    pub authenticated: bool,
    pub needs_onboarding: bool,
    pub storage_backend: String,
    pub notifications: NotificationChannels,
    pub line_profile: Option<LineProfileDto>,
    pub member: Option<MemberSummaryDto>,
    /// This person's devices load encrypted photos and videos from Drive themselves.
    pub direct_reading: bool,
}

#[derive(Debug, Serialize)]
pub struct NotificationChannels {
    pub line_messaging: bool,
    pub ntfy: bool,
}

#[derive(Debug, Serialize)]
pub struct LineProfileDto {
    pub display_name: String,
    pub picture_url: String,
}

#[derive(Debug, Serialize)]
pub struct MemberSummaryDto {
    pub id: String,
    pub short_name: String,
    pub full_name: String,
    pub role: String,
    pub avatar_url: String,
}

pub async fn line_start(
    State(state): State<AppState>,
    jar: CookieJar,
    headers: HeaderMap,
    Query(query): Query<LineStartQuery>,
) -> Result<Response, AppError> {
    let browser = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .and_then(Browser::from_user_agent);
    let pkce = generate_pkce(browser);
    let payload = OAuthStatePayload {
        state: pkce.state.clone(),
        nonce: pkce.nonce.clone(),
        code_verifier: pkce.code_verifier.clone(),
        exp: Utc::now().timestamp() + 600,
        share: query.share,
    };
    let signed = sign_oauth_payload(&state.config.session_secret, &payload)?;
    let cookie = build_cookie(&state.config, OAUTH_COOKIE_NAME, signed, 600);
    let url = build_authorize_url(&state.config.line, &pkce);

    Ok((jar.add(cookie), Redirect::to(&url)).into_response())
}

pub async fn line_callback(
    State(state): State<AppState>,
    jar: CookieJar,
    Query(query): Query<LineCallbackQuery>,
) -> Result<Response, AppError> {
    let started_here = jar
        .get(OAUTH_COOKIE_NAME)
        .and_then(|cookie| verify_oauth_payload(&state.config.session_secret, cookie.value()).ok())
        .filter(|started| query.state.as_ref() == Some(&started.state));
    if started_here.is_none()
        && let Some(page) = query.way_back(&state.config.frontend_origin)
    {
        return Ok(Redirect::to(&page).into_response());
    }
    // Someone who came from a share link goes back to it, whatever comes of the login.
    let link = started_here
        .as_ref()
        .and_then(|started| started.share.as_deref())
        .map(|token| {
            let origin = &state.config.frontend_origin;
            format!("{origin}/?share={}", urlencoding::encode(token))
        });

    if let Some(err) = query.error {
        METRICS.login("cancelled");
        let desc = query.error_description.unwrap_or(err);
        let desc = urlencoding::encode(&desc);
        let redirect_url = match link {
            Some(link) => format!("{link}&auth_error={desc}"),
            None => format!("{}/?auth_error={desc}", state.config.frontend_origin),
        };
        return Ok((
            jar.remove(clear_cookie(&state.config, OAUTH_COOKIE_NAME)),
            Redirect::to(&redirect_url),
        )
            .into_response());
    }

    let Some(oauth_state) = started_here else {
        // LINE came back to another browser than the one the login started in, and there is no
        // way back, for example to a private tab. Trying again from here works.
        METRICS.login("other_browser");
        let redirect_url = format!("{}/?auth_error=browser", state.config.frontend_origin);
        return Ok(Redirect::to(&redirect_url).into_response());
    };

    let code = query
        .code
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("Missing OAuth authorization code".into()))?;

    let claims = exchange_code_and_verify(
        &state.http,
        &state.config.line,
        code,
        &oauth_state.code_verifier,
        &oauth_state.nonce,
    )
    .await
    .inspect_err(|_| METRICS.login("failed"))?;

    let existing_member = db::get_member_by_line_id(&state.db, &claims.sub).await?;
    let display_name = claims.name.unwrap_or_else(|| "LINE User".to_string());
    let picture_url = claims.picture.unwrap_or_default();

    let session_token = create_session(
        &state,
        existing_member.as_ref().map(|m| m.id.as_str()),
        &claims.sub,
        &display_name,
        &picture_url,
    )
    .await?;
    METRICS.login("ok");

    let ttl_secs = state.config.session_ttl_days * 86_400;
    let session_cookie = build_cookie(&state.config, SESSION_COOKIE_NAME, session_token, ttl_secs);
    let cleared_oauth = clear_cookie(&state.config, OAUTH_COOKIE_NAME);

    let destination = match link {
        Some(link) => link,
        None if existing_member.is_some() => state.config.frontend_origin.clone(),
        None => format!("{}/?onboarding=1", state.config.frontend_origin),
    };

    Ok((
        jar.remove(cleared_oauth).add(session_cookie),
        Redirect::to(&destination),
    )
        .into_response())
}

pub async fn me(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, Json<AuthMeResponse>), AppError> {
    let session_ctx = load_session_from_jar(&state, &jar).await?;
    let channels = NotificationChannels {
        line_messaging: state.notifier.line_enabled,
        ntfy: state.notifier.ntfy_enabled,
    };

    let Some(ctx) = session_ctx else {
        return Ok((
            jar,
            Json(AuthMeResponse {
                authenticated: false,
                needs_onboarding: false,
                storage_backend: state.config.storage_backend.as_str().to_string(),
                notifications: channels,
                line_profile: None,
                member: None,
                direct_reading: false,
            }),
        ));
    };

    // Whoever keeps visiting stays signed in.
    let jar = extend_session(&state, jar, state.config.session_ttl_days).await?;

    let needs_onboarding = ctx.member.is_none();
    let direct_reading = match &ctx.member {
        Some(member) => super::direct_reading::is_for(&state, member).await?,
        None => false,
    };
    let member = ctx.member.map(|m| MemberSummaryDto {
        full_name: m.full_or_short_name().to_string(),
        id: m.id,
        short_name: m.short_name,
        role: m.role,
        avatar_url: if m.avatar_url.is_empty() {
            ctx.session.line_picture_url.clone()
        } else {
            m.avatar_url
        },
    });

    Ok((
        jar,
        Json(AuthMeResponse {
            authenticated: true,
            needs_onboarding,
            storage_backend: state.config.storage_backend.as_str().to_string(),
            notifications: channels,
            line_profile: Some(LineProfileDto {
                display_name: ctx.session.line_display_name,
                picture_url: ctx.session.line_picture_url,
            }),
            member,
            direct_reading,
        }),
    ))
}

async fn check_invite_code(
    state: &AppState,
    ctx: &SessionContext,
    code: &str,
) -> Result<(), AppError> {
    if ctx.member.is_some() {
        return Err(AppError::BadRequest(
            "Already linked to a family member".into(),
        ));
    }
    let line_user_id = &ctx.session.line_user_id;
    if state.join_limiter.is_blocked(line_user_id) {
        return Err(AppError::TooManyRequests(
            "招待コードの入力回数が上限に達しました。1時間ほどしてからお試しください".into(),
        ));
    }
    if hash_invite_code(code) != state.config.family_invite_code_hash {
        state.join_limiter.record_failure(line_user_id);
        METRICS.wrong_code("invite");
        return Err(AppError::Forbidden("招待コードが正しくありません".into()));
    }
    if !db::may_join(&state.db, line_user_id).await? {
        return Err(shut_out());
    }
    Ok(())
}

fn shut_out() -> AppError {
    AppError::Forbidden(
        "このLINEアカウントでは、いまはアルバムに参加できません。家族のオーナーに聞いてください。"
            .into(),
    )
}

/// Who can be picked when joining. Names are private, so the invite code comes first.
pub async fn join_options(
    State(state): State<AppState>,
    ctx: SessionContext,
    Json(req): Json<JoinOptionsRequest>,
) -> Result<Json<JoinOptionsResponse>, AppError> {
    check_invite_code(&state, &ctx, &req.invite_code).await?;
    let is_new = !db::has_owner(&state.db).await?;
    let members = db::list_members(&state.db)
        .await?
        .into_iter()
        .filter(|m| m.can_login)
        .map(|m| JoinOptionDto {
            full_name: m.full_or_short_name().to_string(),
            taken: m
                .line_user_id
                .is_some_and(|id| id != ctx.session.line_user_id),
            id: m.id,
            short_name: m.short_name,
        })
        .collect();
    Ok(Json(JoinOptionsResponse {
        family_name: state.config.family_name.clone(),
        is_new,
        members,
    }))
}

pub async fn join_family(
    State(state): State<AppState>,
    ctx: SessionContext,
    Json(req): Json<JoinRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    check_invite_code(&state, &ctx, &req.invite_code).await?;

    let member = db::get_member_by_id(&state.db, &req.member_id)
        .await?
        .ok_or_else(|| AppError::NotFound("選択されたメンバーが見つかりません".into()))?;
    if !member.can_login {
        return Err(AppError::BadRequest(
            "このメンバーはログイン対象外です".into(),
        ));
    }

    let claimed = db::claim_member(
        &state.db,
        &member.id,
        &ctx.session.line_user_id,
        &ctx.session.line_picture_url,
    )
    .await?;
    match claimed {
        Claim::Done => {}
        Claim::Unavailable => {
            return Err(AppError::Forbidden(
                "このメンバーには既に別のLINEアカウントが紐づいています".into(),
            ));
        }
        Claim::ShutOut => return Err(shut_out()),
    }
    // Photos of a retired member may have moved to this one.
    state.album_sync.notify_one();

    Ok(Json(
        serde_json::json!({ "ok": true, "member_id": member.id }),
    ))
}

/// Starts a new album. The invite code comes from the server's settings, so until the owner has
/// passed it on nobody else can.
pub async fn found_album(
    State(state): State<AppState>,
    ctx: SessionContext,
    Json(req): Json<FoundRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    check_invite_code(&state, &ctx, &req.invite_code).await?;
    let names = tidy_names(&req.short_name, &req.full_name, &req.reading)?;
    let member_id = db::found_album(
        &state.db,
        &names,
        &ctx.session.line_user_id,
        &ctx.session.line_picture_url,
    )
    .await?
    .ok_or_else(|| {
        AppError::Conflict(
            "このアルバムはもう始まっています。画面を開き直して、お名前を選んでください。".into(),
        )
    })?;
    Ok(Json(
        serde_json::json!({ "ok": true, "member_id": member_id }),
    ))
}

pub async fn logout(State(state): State<AppState>, jar: CookieJar) -> Result<Response, AppError> {
    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        let id_hash = hash_session_token(cookie.value());
        sqlx::query("DELETE FROM sessions WHERE id_hash = ?")
            .bind(id_hash)
            .execute(&state.db)
            .await?;
    }

    Ok((
        jar.remove(clear_cookie(&state.config, SESSION_COOKIE_NAME)),
        Json(serde_json::json!({ "ok": true })),
    )
        .into_response())
}
