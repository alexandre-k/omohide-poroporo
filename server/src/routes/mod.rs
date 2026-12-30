pub mod announcements;
pub mod auth;
pub mod deletes;
pub mod direct_reading;
pub mod duplicates;
pub mod edits;
pub mod encryption;
pub mod family;
mod file_version;
pub mod media;
pub mod moments;
pub mod notifications;
pub mod on_this_day;
mod page_safety;
pub mod previews;
pub mod problems;
pub mod push;
pub mod reactions;
pub mod screen_copies;
pub mod shared_media;
pub mod shares;
pub mod slideshow;
pub mod space;

#[cfg(test)]
mod album_folder_tests;
#[cfg(test)]
mod announcement_tests;
#[cfg(test)]
mod backup_tests;
#[cfg(test)]
mod change_tests;
#[cfg(test)]
mod direct_reading_tests;
#[cfg(test)]
mod direct_upload_tests;
#[cfg(test)]
mod drive_tests;
#[cfg(test)]
mod duplicate_tests;
#[cfg(test)]
mod encryption_check_tests;
#[cfg(test)]
mod encryption_tests;
#[cfg(test)]
mod family_tests;
#[cfg(test)]
mod light_viewing_tests;
#[cfg(test)]
mod metrics_tests;
#[cfg(test)]
mod on_this_day_tests;
#[cfg(test)]
mod people_tests;
#[cfg(test)]
mod preview_tests;
#[cfg(test)]
mod problem_tests;
#[cfg(test)]
mod push_tests;
#[cfg(test)]
mod reaction_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod share_tests;
#[cfg(test)]
mod slideshow_tests;
#[cfg(test)]
mod space_tests;
#[cfg(test)]
mod test_app;
#[cfg(test)]
mod test_bot;
#[cfg(test)]
pub mod test_drive;
#[cfg(test)]
pub mod timeline_tests;

use axum::{
    Json, Router,
    extract::Request,
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
};
use serde_json::json;
use tower::ServiceBuilder;
use tower_http::{
    cors::CorsLayer, services::ServeDir, set_header::SetResponseHeaderLayer, trace::TraceLayer,
};

use crate::{metrics, state::AppState};

pub fn build_router(state: AppState) -> Router {
    let origin = state
        .config
        .frontend_origin
        .parse::<HeaderValue>()
        .expect("FRONTEND_ORIGIN must be a valid HTTP header value");

    let cors = CorsLayer::new()
        .allow_origin(origin)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION, header::RANGE])
        .expose_headers([header::CONTENT_DISPOSITION]);

    let router = Router::new()
        .route("/healthz", get(healthz))
        // Auth
        .route("/api/auth/line/start", get(auth::line_start))
        .route("/api/auth/line/callback", get(auth::line_callback))
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/join/options", post(auth::join_options))
        .route("/api/auth/join", post(auth::join_family))
        .route("/api/auth/found", post(auth::found_album))
        .route("/api/auth/logout", post(auth::logout))
        // Family & albums
        .route("/api/family", get(moments::get_family))
        .route(
            "/api/family/people",
            get(family::list_people).post(family::add_person),
        )
        .route(
            "/api/family/people/{id}",
            patch(family::update_person).delete(family::remove_person),
        )
        .route(
            "/api/family/people/{id}/restore",
            post(family::restore_person),
        )
        .route(
            "/api/albums/{member_id}",
            get(moments::get_album).delete(deletes::delete_album),
        )
        .route(
            "/api/albums/{member_id}/deletion",
            get(deletes::preview_album_deletion),
        )
        .route(
            "/api/albums/{member_id}/subscription",
            patch(moments::toggle_album_subscription),
        )
        // Moments
        .route(
            "/api/moments",
            get(moments::list_moments).post(moments::commit_moment),
        )
        .route(
            "/api/moments/announce",
            post(announcements::announce_moments),
        )
        .route(
            "/api/moments/{id}",
            get(moments::get_moment)
                .patch(edits::update_moment)
                .delete(deletes::delete_moment),
        )
        .route("/api/moments/{id}/preview", put(previews::store_preview))
        .route(
            "/api/moments/{id}/screen",
            put(screen_copies::store_screen_copy),
        )
        .route("/api/on-this-day", get(on_this_day::get_on_this_day))
        .route("/api/uploads/duplicates", post(duplicates::find_duplicates))
        // Hearts & comments
        .route("/api/reactions", get(reactions::list_reactions))
        .route(
            "/api/moments/{id}/heart",
            put(reactions::give_heart).delete(reactions::take_back_heart),
        )
        .route("/api/moments/{id}/comments", post(reactions::add_comment))
        .route("/api/comments/{id}", delete(reactions::delete_comment))
        // Uploads
        .route("/api/uploads/init", post(moments::init_upload))
        .route(
            "/api/uploads/{id}/content",
            put(moments::upload_proxy_content),
        )
        .route("/api/uploads/{id}/resume", post(moments::resume_upload))
        .route("/api/uploads/{id}/thumb", put(moments::upload_proxy_thumb))
        // Media streaming / presigned redirect
        .route("/api/media/{id}", get(media::get_media))
        .route("/api/media/{id}/direct", get(direct_reading::open_original))
        .route(
            "/api/direct-reading",
            get(direct_reading::get_setting).patch(direct_reading::change_setting),
        )
        .route("/api/slideshow", get(slideshow::list_items))
        // Notifications & subscribers
        .route("/api/notifications", get(notifications::list_notifications))
        .route(
            "/api/notifications/read-all",
            post(notifications::mark_all_read),
        )
        .route(
            "/api/notifications/{id}",
            delete(deletes::delete_notification),
        )
        .route(
            "/api/notifications/{id}/read",
            post(notifications::mark_one_read),
        )
        .route("/api/subscribers", get(notifications::list_subscribers))
        .route(
            "/api/subscribers/{member_id}",
            patch(notifications::update_subscriber),
        )
        // Notifications on this phone, and signing in the album on its home screen
        .route("/api/push", get(push::status))
        .route(
            "/api/push/subscription",
            put(push::subscribe).delete(push::unsubscribe),
        )
        .route("/api/push/received/{id}", post(push::received))
        .route("/api/auth/number", post(push::pairing_number))
        .route("/api/auth/number/redeem", post(push::redeem_number))
        .route("/api/problems", get(problems::list_problems))
        .route("/api/space", get(space::get_space))
        .route(
            "/api/encryption",
            get(encryption::get_encryption).patch(encryption::update_encryption),
        )
        .route(
            "/api/encryption/check",
            get(encryption::get_check)
                .post(encryption::start_check)
                .delete(encryption::stop_check),
        )
        // Share links
        .route(
            "/api/shares",
            get(shares::list_shares).post(shares::create_share),
        )
        .route("/api/shares/{token}", delete(deletes::delete_share))
        .route("/api/s/{token}", get(shares::resolve_share))
        .layer(cors);

    // The UI only uses `/` plus query parameters, so unknown paths stay 404.
    let router = match &state.config.static_dir {
        Some(dir) => {
            let policy = page_safety::page_policy(&state.config, dir);
            router.fallback_service(
                ServiceBuilder::new()
                    .layer(middleware::from_fn(move |request: Request, next: Next| {
                        set_page_headers(policy.clone(), request, next)
                    }))
                    .service(ServeDir::new(dir)),
            )
        }
        None => router,
    };

    page_safety::with_headers(router, &state.config)
        // Nothing here is for search engines, least of all what a share link opens.
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(metrics::measure))
        .with_state(state)
}

/// Every visit gets the newest page. A phone that restores a tab shows even a page that it should
/// have asked about first, so the start page is not kept at all. The files it names have a hash of
/// what is in them, so those never change.
async fn set_page_headers(policy: HeaderValue, request: Request, next: Next) -> Response {
    let has_hash = request.uri().path().starts_with("/assets/");
    // It asks Google Drive for files, and goes by its own headers and not by those of the page.
    let is_worker = request.uri().path() == "/sw.js";
    let mut response = next.run(request).await;
    let is_page = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"));
    let is_there = response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED;
    let caching = match (is_there, has_hash) {
        (true, true) => "public, max-age=31536000, immutable",
        (true, false) if !is_page => "no-cache",
        _ => "no-store",
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(caching));
    if is_page || is_worker {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    response
}

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "ok": true }))
}
