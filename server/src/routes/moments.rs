use std::collections::HashMap;

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, header},
};
use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    auth::session::AuthMember,
    db::{self, MomentRow, UploadRow},
    error::AppError,
    metrics::METRICS,
    notify::{MomentCreatedEvent, NotifyTargets},
    search,
    state::AppState,
    storage::{DirectState, DirectUpload, UploadHint, UploadTarget, ext_from_mime},
};

use super::announcements::announce;

#[derive(Debug, Serialize)]
pub struct MemberDto {
    pub id: String,
    pub short_name: String,
    pub full_name: String,
    pub avatar: String,
    pub cover_image: String,
    pub album_link: String,
    pub photo_count: i64,
    pub video_count: i64,
    pub can_login: bool,
    /// Lets everybody see whom to ask when somebody has to be added.
    pub is_owner: bool,
    pub subscribed: bool,
}

#[derive(Debug, Serialize)]
pub struct FamilyResponse {
    pub family_name: String,
    pub storage_backend: String,
    pub moment_count: i64,
    pub members: Vec<MemberDto>,
}

#[derive(Debug, Serialize)]
pub struct MomentDto {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub author_avatar: String,
    pub people: Vec<String>,
    #[serde(rename = "type")]
    pub media_type: String,
    pub duration_sec: Option<i64>,
    pub title: String,
    pub caption: String,
    pub image_url: String,
    /// False for a video whose phone could not make one: `image_url` has nothing to show then.
    pub has_preview: bool,
    pub media_url: String,
    /// A photo in the size of a screen, once a phone has made that.
    pub screen_url: Option<String>,
    pub captured_at: i64,
    /// False: nobody knows when it was taken, and `captured_at` is only good to sort by.
    pub date_known: bool,
    pub created_at: i64,
    /// Where it was taken, like 京都府 京都市左京区, and that position to about a kilometre.
    pub place: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// The phone or camera.
    pub camera: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListMomentsQuery {
    /// Member ids separated by commas: moments with any of them.
    pub person: Option<String>,
    #[serde(rename = "type")]
    pub media_type: Option<String>,
    #[serde(default)]
    pub order: MomentOrder,
    /// Words that the caption, the comments or the names of the people in it have to contain.
    pub text: Option<String>,
    /// Starts with the moments before this second instead of the newest.
    pub before: Option<i64>,
    /// `next_cursor` or, with `direction=newer`, `newer_cursor` of the page before.
    pub cursor: Option<String>,
    #[serde(default)]
    pub direction: Direction,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MomentOrder {
    /// By the date the photo was taken.
    #[default]
    Captured,
    /// By when it was added to the album.
    Posted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Older,
    Newer,
}

/// Newest first, in either direction.
#[derive(Debug, Serialize)]
pub struct MomentPage {
    pub moments: Vec<MomentDto>,
    pub next_cursor: Option<String>,
    pub newer_cursor: Option<String>,
    /// How many moments match in all, and how many of them are newer than this page. On the first
    /// page only.
    pub total: Option<i64>,
    pub newer: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct InitUploadRequest {
    pub mime_type: String,
    pub thumb_mime_type: Option<String>,
    pub media_type: String,
    pub size_bytes: Option<i64>,
    /// Pages from before encryption do not know how. Their files come through this server.
    #[serde(default)]
    pub can_encrypt: bool,
}

#[derive(Debug, Serialize)]
pub struct InitUploadResponse {
    pub upload_id: String,
    pub backend: String,
    pub media: UploadTarget,
    pub thumb: Option<UploadTarget>,
}

#[derive(Debug, Serialize)]
pub struct ResumeUploadResponse {
    pub stored: bool,
    pub received: i64,
    pub upload_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CommitMomentRequest {
    pub upload_id: String,
    pub duration_sec: Option<i64>,
    /// False when the browser could not make the thumbnail it had reserved.
    #[serde(default = "yes")]
    pub has_thumb: bool,
    pub people: Vec<String>,
    pub caption: String,
    pub notify_subscribers: bool,
    pub captured_at: Option<i64>,
    /// Of a file that the page encrypted, to find it when it is picked again.
    pub md5: Option<String>,
    /// The camera wrote no date, so this is only that of the file.
    #[serde(default)]
    pub date_is_guess: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct SubscriptionToggleRequest {
    pub enabled: bool,
}

pub async fn get_family(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<FamilyResponse>, AppError> {
    let members = db::list_members(&state.db).await?;

    let counts: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT mp.member_id, m.media_type, COUNT(*)
         FROM moment_people mp
         JOIN moments m ON m.id = mp.moment_id
         GROUP BY mp.member_id, m.media_type",
    )
    .fetch_all(&state.db)
    .await?;

    let mut photo_counts: HashMap<String, i64> = HashMap::new();
    let mut video_counts: HashMap<String, i64> = HashMap::new();
    for (member_id, media_type, count) in counts {
        if media_type == "video" {
            *video_counts.entry(member_id).or_default() += count;
        } else {
            *photo_counts.entry(member_id).or_default() += count;
        }
    }

    let subs: Vec<(String, i64)> = sqlx::query_as(
        "SELECT album_member_id, enabled FROM album_subscriptions WHERE subscriber_member_id = ?",
    )
    .bind(&auth.member.id)
    .fetch_all(&state.db)
    .await?;
    let sub_map: HashMap<String, bool> = subs.into_iter().map(|(k, v)| (k, v != 0)).collect();

    // SQLite takes the other columns from the row that holds the maximum.
    let latest: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT mp.member_id, m.id, MAX(m.captured_at)
         FROM moment_people mp
         JOIN moments m ON m.id = mp.moment_id
         GROUP BY mp.member_id",
    )
    .fetch_all(&state.db)
    .await?;
    let latest: HashMap<String, String> = latest
        .into_iter()
        .map(|(member_id, moment_id, _)| (member_id, moment_id))
        .collect();

    let member_dtos = members
        .into_iter()
        .map(|m| {
            let subscribed = sub_map.get(&m.id).copied().unwrap_or(true);
            let album_link = format!("{}/?album={}", state.config.frontend_origin, m.id);
            MemberDto {
                full_name: m.full_or_short_name().to_string(),
                photo_count: photo_counts.get(&m.id).copied().unwrap_or(0),
                video_count: video_counts.get(&m.id).copied().unwrap_or(0),
                subscribed,
                album_link,
                avatar: m.avatar_url.clone(),
                cover_image: match latest.get(&m.id) {
                    Some(moment_id) => thumb_url(&state, moment_id),
                    None if m.cover_url.is_empty() => m.avatar_url,
                    None => m.cover_url,
                },
                can_login: m.can_login,
                is_owner: m.role == "owner",
                id: m.id,
                short_name: m.short_name,
            }
        })
        .collect();

    let (moment_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM moments")
        .fetch_one(&state.db)
        .await?;

    Ok(Json(FamilyResponse {
        family_name: state.config.family_name.clone(),
        storage_backend: state.config.storage_backend.as_str().to_string(),
        moment_count,
        members: member_dtos,
    }))
}

pub async fn list_moments(
    State(state): State<AppState>,
    _auth: AuthMember,
    Query(query): Query<ListMomentsQuery>,
) -> Result<Json<MomentPage>, AppError> {
    Ok(Json(moment_page(&state, &query).await?))
}

/// A page row: the moment, and what settles the order within the same second.
#[derive(sqlx::FromRow)]
struct PageRow {
    #[sqlx(flatten)]
    moment: MomentRow,
    row_id: i64,
}

/// One part of the album. The next one starts after the last moment of this one and not at a
/// count, so posts that come or go in between neither repeat nor hide anything.
async fn moment_page(state: &AppState, query: &ListMomentsQuery) -> Result<MomentPage, AppError> {
    let limit = query.limit.unwrap_or(30).clamp(1, 100) as usize;
    let filters = Filters::new(state, query).await?;
    let column = match query.order {
        MomentOrder::Captured => "m.captured_at",
        MomentOrder::Posted => "m.created_at",
    };
    let position = |row: &PageRow| {
        let at = match query.order {
            MomentOrder::Captured => row.moment.captured_at,
            MomentOrder::Posted => row.moment.created_at,
        };
        format!("{at}.{}", row.row_id)
    };
    // Rows count from 1, so 0 stands before the first row of that second.
    let start = match &query.cursor {
        Some(cursor) => Some(parse_cursor(cursor)?),
        None => query.before.map(|at| (at, 0)),
    };
    let beyond = |sql: &mut QueryBuilder<'_, Sqlite>, sign: &str| {
        if let Some((at, row_id)) = start {
            sql.push(format_args!(" AND ({column}, m.rowid) {sign} ("))
                .push_bind(at)
                .push(", ")
                .push_bind(row_id)
                .push(")");
        }
    };

    let (sign, sort) = match query.direction {
        Direction::Older => ("<", "DESC"),
        Direction::Newer => (">", "ASC"),
    };
    let mut sql = filters.select("m.*, m.rowid AS row_id");
    beyond(&mut sql, sign);
    // One more than asked for tells whether there is a next page.
    sql.push(format_args!(
        " ORDER BY {column} {sort}, m.rowid {sort} LIMIT {}",
        limit + 1
    ));
    let mut rows: Vec<PageRow> = sql.build_query_as().fetch_all(&state.db).await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let onwards = rows.last().filter(|_| more).map(position);

    let mut page = MomentPage {
        moments: Vec::new(),
        next_cursor: None,
        newer_cursor: None,
        total: None,
        newer: None,
    };
    if query.direction == Direction::Newer {
        page.newer_cursor = onwards;
        rows.reverse();
    } else {
        page.next_cursor = onwards;
        if query.cursor.is_none() {
            let mut sql = filters.select("COUNT(*)");
            page.total = Some(sql.build_query_scalar().fetch_one(&state.db).await?);
            let newer: i64 = if start.is_some() {
                let mut sql = filters.select("COUNT(*)");
                beyond(&mut sql, ">");
                sql.build_query_scalar().fetch_one(&state.db).await?
            } else {
                0
            };
            page.newer = Some(newer);
            page.newer_cursor = start
                .filter(|_| newer > 0)
                .map(|(at, _)| rows.first().map_or(format!("{at}.0"), position));
        }
    }
    let rows = rows.into_iter().map(|row| row.moment).collect();
    page.moments = hydrate_moments(state, rows).await?;
    Ok(page)
}

struct Filters {
    people: Vec<String>,
    media_type: Option<String>,
    /// The ids that a text search found, as a JSON list.
    found: Option<String>,
}

impl Filters {
    async fn new(state: &AppState, query: &ListMomentsQuery) -> Result<Self, AppError> {
        let found = match &query.text {
            Some(text) => search::find_moments(&state.db, text).await?,
            None => None,
        };
        let person = query.person.as_deref().unwrap_or_default();
        let media_type = query.media_type.clone();
        Ok(Self {
            people: person
                .split(',')
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .collect(),
            media_type: media_type.filter(|t| t == "photo" || t == "video"),
            found: found.map(|ids| serde_json::json!(ids).to_string()),
        })
    }

    fn select(&self, columns: &str) -> QueryBuilder<'_, Sqlite> {
        let mut sql = QueryBuilder::new(format!("SELECT {columns} FROM moments m WHERE TRUE"));
        if !self.people.is_empty() {
            sql.push(
                " AND EXISTS (SELECT 1 FROM moment_people mp
                              WHERE mp.moment_id = m.id AND mp.member_id IN (",
            );
            let mut ids = sql.separated(", ");
            for id in &self.people {
                ids.push_bind(id);
            }
            sql.push("))");
        }
        if let Some(media_type) = &self.media_type {
            sql.push(" AND m.media_type = ").push_bind(media_type);
        }
        if let Some(found) = &self.found {
            sql.push(" AND m.id IN (SELECT value FROM json_each(")
                .push_bind(found)
                .push("))");
        }
        sql
    }
}

fn parse_cursor(cursor: &str) -> Result<(i64, i64), AppError> {
    cursor
        .split_once('.')
        .and_then(|(at, row_id)| Some((at.parse().ok()?, row_id.parse().ok()?)))
        .ok_or_else(|| AppError::BadRequest("Invalid cursor".into()))
}

pub async fn get_moment(
    State(state): State<AppState>,
    _auth: AuthMember,
    Path(moment_id): Path<String>,
) -> Result<Json<MomentDto>, AppError> {
    let row = sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
        .bind(&moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Moment not found".into()))?;
    let mut hydrated = hydrate_moments(&state, vec![row]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}

pub async fn get_album(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
    Query(query): Query<ListMomentsQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let _member = db::get_member_by_id(&state.db, &member_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Album member not found".into()))?;

    let sub: Option<(i64,)> = sqlx::query_as(
        "SELECT enabled FROM album_subscriptions WHERE subscriber_member_id = ? AND album_member_id = ?",
    )
    .bind(&auth.member.id)
    .bind(&member_id)
    .fetch_optional(&state.db)
    .await?;

    let query = ListMomentsQuery {
        person: Some(member_id.clone()),
        ..query
    };
    let page = moment_page(&state, &query).await?;
    Ok(Json(serde_json::json!({
        "member_id": member_id,
        "subscribed": sub.map(|(e,)| e != 0).unwrap_or(true),
        "moments": page.moments,
        "next_cursor": page.next_cursor,
        "total": page.total,
    })))
}

pub async fn toggle_album_subscription(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
    Json(req): Json<SubscriptionToggleRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    sqlx::query(
        "INSERT INTO album_subscriptions (subscriber_member_id, album_member_id, enabled)
         VALUES (?, ?, ?)
         ON CONFLICT(subscriber_member_id, album_member_id)
         DO UPDATE SET enabled = excluded.enabled",
    )
    .bind(&auth.member.id)
    .bind(&member_id)
    .bind(if req.enabled { 1i64 } else { 0i64 })
    .execute(&state.db)
    .await?;

    Ok(Json(
        serde_json::json!({ "ok": true, "enabled": req.enabled }),
    ))
}

pub async fn init_upload(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(req): Json<InitUploadRequest>,
) -> Result<Json<InitUploadResponse>, AppError> {
    if req.media_type != "photo" && req.media_type != "video" {
        return Err(AppError::BadRequest(
            "media_type must be 'photo' or 'video'".into(),
        ));
    }

    let upload_id = format!("u-{}", Uuid::new_v4().simple());
    let now = Utc::now();
    let ext = ext_from_mime(&req.mime_type);
    let object_key = format!("{:04}-{:02}/{upload_id}.{ext}", now.year(), now.month());

    let (thumb_key, thumb_mime) = if let Some(tm) = req.thumb_mime_type.as_deref() {
        let t_ext = ext_from_mime(tm);
        (
            Some(format!(
                "{:04}-{:02}/thumbs/{upload_id}.{t_ext}",
                now.year(),
                now.month()
            )),
            Some(tm.to_string()),
        )
    } else {
        (None, None)
    };

    let backend = state.storage.backend_kind();
    let size_bytes = req.size_bytes.unwrap_or(0);
    let via_server = state
        .storage
        .prepare_upload(&upload_id, &object_key, &req.mime_type, false)
        .await?;
    let needs_server = match state.storage.encryption() {
        Some(encryption) => !req.can_encrypt && encryption.encrypts_new_files().await?,
        None => false,
    };
    let direct_uploads = state.storage.direct_uploads().filter(|_| !needs_server);
    let media_target = match (direct_uploads, via_server) {
        (Some(direct), UploadTarget::Proxy { upload_url }) if size_bytes > 0 => {
            let upload = direct_upload(&state, &object_key, &req.mime_type, size_bytes);
            let opened = direct.open(&upload).await;
            match opened.inspect_err(|_| METRICS.upload(&req.media_type, "failed"))? {
                DirectState::Open {
                    upload_url: direct_url,
                    seal,
                    ..
                } => UploadTarget::Direct {
                    upload_url: direct_url,
                    fallback_url: upload_url,
                    encryption: seal.map(Into::into),
                },
                DirectState::Stored => UploadTarget::Proxy { upload_url },
            }
        }
        (_, target) => target,
    };
    let thumb_target = match (&thumb_key, &thumb_mime) {
        (Some(k), Some(m)) => Some(state.storage.prepare_upload(&upload_id, k, m, true).await?),
        _ => None,
    };

    sqlx::query(
        "INSERT INTO uploads (id, member_id, backend, object_key, thumb_object_key, mime_type, thumb_mime_type, size_bytes, media_type, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?)",
    )
    .bind(&upload_id)
    .bind(&auth.member.id)
    .bind(backend.as_str())
    .bind(&object_key)
    .bind(&thumb_key)
    .bind(&req.mime_type)
    .bind(&thumb_mime)
    .bind(size_bytes)
    .bind(&req.media_type)
    .bind(now.timestamp())
    .execute(&state.db)
    .await?;
    METRICS.upload(&req.media_type, "started");

    Ok(Json(InitUploadResponse {
        upload_id,
        backend: backend.as_str().to_string(),
        media: media_target,
        thumb: thumb_target,
    }))
}

/// How far a file got that the browser sends straight to the storage service, and where the rest
/// goes. The address may be a new one.
pub async fn resume_upload(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(upload_id): Path<String>,
) -> Result<Json<ResumeUploadResponse>, AppError> {
    let upload = load_owned_upload(&state, &upload_id, &auth.member.id).await?;
    let stored = ResumeUploadResponse {
        stored: true,
        received: upload.size_bytes,
        upload_url: None,
    };
    if upload.status != "pending" {
        return Ok(Json(stored));
    }
    let direct = state
        .storage
        .direct_uploads()
        .filter(|_| upload.size_bytes > 0)
        .ok_or_else(|| AppError::BadRequest("This upload cannot be resumed".into()))?;
    let upload = direct_upload(
        &state,
        &upload.object_key,
        &upload.mime_type,
        upload.size_bytes,
    );
    Ok(Json(match direct.open(&upload).await? {
        DirectState::Stored => stored,
        DirectState::Open {
            upload_url,
            received,
            ..
        } => ResumeUploadResponse {
            stored: false,
            received: received as i64,
            upload_url: Some(upload_url),
        },
    }))
}

fn direct_upload<'a>(
    state: &'a AppState,
    object_key: &'a str,
    mime_type: &'a str,
    size_bytes: i64,
) -> DirectUpload<'a> {
    DirectUpload {
        object_key,
        mime_type,
        size: size_bytes as u64,
        browser_origin: &state.config.frontend_origin,
    }
}

pub async fn upload_proxy_content(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(upload_id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<serde_json::Value>, AppError> {
    let upload = load_owned_upload(&state, &upload_id, &auth.member.id).await?;
    if state.storage.direct_uploads().is_some() && upload.size_bytes > 0 {
        tracing::warn!(
            size = upload.size_bytes,
            "a file comes through the server because the browser could not send it to Drive"
        );
    }
    let stored_key = state
        .storage
        .put_object(
            &UploadHint {
                object_key: upload.object_key,
                mime_type: upload.mime_type,
                is_thumb: false,
            },
            body,
            content_length(&headers),
        )
        .await
        .inspect_err(|_| METRICS.upload(&upload.media_type, "failed"))?;

    sqlx::query("UPDATE uploads SET object_key = ?, status = 'uploaded' WHERE id = ? AND status != 'committed'")
        .bind(&stored_key)
        .bind(&upload_id)
        .execute(&state.db)
        .await?;

    Ok(Json(
        serde_json::json!({ "ok": true, "object_key": stored_key }),
    ))
}

pub async fn upload_proxy_thumb(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(upload_id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<serde_json::Value>, AppError> {
    let upload = load_owned_upload(&state, &upload_id, &auth.member.id).await?;
    let thumb_key = upload
        .thumb_object_key
        .ok_or_else(|| AppError::BadRequest("No thumbnail reserved for this upload".into()))?;
    let thumb_mime = upload
        .thumb_mime_type
        .unwrap_or_else(|| "image/webp".to_string());

    let stored_key = state
        .storage
        .put_object(
            &UploadHint {
                object_key: thumb_key,
                mime_type: thumb_mime,
                is_thumb: true,
            },
            body,
            content_length(&headers),
        )
        .await?;

    sqlx::query("UPDATE uploads SET thumb_object_key = ? WHERE id = ?")
        .bind(&stored_key)
        .bind(&upload_id)
        .execute(&state.db)
        .await?;

    Ok(Json(
        serde_json::json!({ "ok": true, "thumb_object_key": stored_key }),
    ))
}

pub async fn commit_moment(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(req): Json<CommitMomentRequest>,
) -> Result<Json<MomentDto>, AppError> {
    let mut upload = load_owned_upload(&state, &req.upload_id, &auth.member.id).await?;
    if upload.status == "committed" {
        // Sent again because the first answer got lost.
        return posted_before(&state, &upload.object_key).await;
    }

    // Only the browser says that it sent the file, so ask the storage service.
    if upload.status == "pending"
        && let Some(direct) = state.storage.direct_uploads()
    {
        let expected = direct_upload(
            &state,
            &upload.object_key,
            &upload.mime_type,
            upload.size_bytes,
        );
        let arrived = direct.confirm(&expected).await.and_then(|key| {
            key.ok_or_else(|| {
                AppError::BadRequest(
                    "ファイルが最後まで届いていませんでした。もう一度お試しください。".into(),
                )
            })
        });
        upload.object_key =
            arrived.inspect_err(|_| METRICS.upload(&upload.media_type, "failed"))?;
    }

    if let (Some(md5), Some(encryption)) = (&req.md5, state.storage.encryption()) {
        encryption.remember_md5(&upload.object_key, md5).await?;
    }

    let now = Utc::now().timestamp();
    // A camera with a wrong clock must not put a photo at the top of the timeline for years.
    let captured_at = req
        .captured_at
        .filter(|taken| (1..=now + 24 * 3600).contains(taken));
    let moment_id = format!("m-{}", Uuid::new_v4().simple());
    let caption = req.caption.trim().to_string();
    let title: String = if caption.is_empty() {
        "新しい思い出".to_string()
    } else {
        caption.chars().take(18).collect()
    };

    // A page left open while the family list changed can still send people who are gone.
    let family = db::list_members(&state.db).await?;
    let mut people = req.people;
    people.retain(|id| family.iter().any(|m| &m.id == id));
    if people.is_empty() {
        people.push(auth.member.id.clone());
    }

    // In one step, so that filing in Drive never sees a moment without its people.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    // On a bad connection the same request can arrive again while the first is still at work.
    let first = sqlx::query(
        "UPDATE uploads SET status = 'committed', object_key = ?
         WHERE id = ? AND status != 'committed'",
    )
    .bind(&upload.object_key)
    .bind(&upload.id)
    .execute(&mut *tx)
    .await?;
    if first.rows_affected() == 0 {
        drop(tx);
        return posted_before(&state, &upload.object_key).await;
    }
    sqlx::query(
        "INSERT INTO moments (id, author_id, media_type, duration_sec, title, caption, storage_backend, object_key, thumb_object_key, mime_type, captured_at, date_is_guess, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&moment_id)
    .bind(&auth.member.id)
    .bind(&upload.media_type)
    .bind(req.duration_sec)
    .bind(&title)
    .bind(&caption)
    .bind(&upload.backend)
    .bind(&upload.object_key)
    .bind(upload.thumb_object_key.filter(|_| req.has_thumb))
    .bind(&upload.mime_type)
    .bind(captured_at.unwrap_or(now))
    .bind(req.date_is_guess || captured_at.is_none())
    .bind(now)
    .execute(&mut *tx)
    .await?;

    for person_id in &people {
        sqlx::query("INSERT OR IGNORE INTO moment_people (moment_id, member_id) VALUES (?, ?)")
            .bind(&moment_id)
            .bind(person_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    METRICS.upload(&upload.media_type, "posted");
    state.album_sync.notify_one();
    state.new_files.notify_one();

    if req.notify_subscribers {
        announce(&state, &auth, std::slice::from_ref(&moment_id)).await?;
    }

    let row = sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE id = ?")
        .bind(&moment_id)
        .fetch_one(&state.db)
        .await?;
    let mut hydrated = hydrate_moments(&state, vec![row]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}

async fn posted_before(state: &AppState, object_key: &str) -> Result<Json<MomentDto>, AppError> {
    let row = sqlx::query_as::<_, MomentRow>("SELECT * FROM moments WHERE object_key = ?")
        .bind(object_key)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::BadRequest("Upload already committed".into()))?;
    let mut hydrated = hydrate_moments(state, vec![row]).await?;
    Ok(Json(hydrated.pop().unwrap()))
}

/// One notification, about one moment or several posted together.
pub struct Announcement {
    /// The one that is shown and linked.
    pub moment_id: String,
    pub target_label: String,
    pub media_label: String,
    pub is_video: bool,
    pub caption: String,
}

/// False when this moment was announced before.
pub async fn create_and_dispatch_notifications(
    state: &AppState,
    auth: &AuthMember,
    announcement: Announcement,
) -> Result<bool, AppError> {
    let Announcement {
        moment_id,
        target_label,
        media_label,
        is_video,
        caption,
    } = announcement;
    let notif_id = format!("n-{}", Uuid::new_v4().simple());
    let thumb_url = thumb_url(state, &moment_id);
    let added = sqlx::query(
        "INSERT INTO notifications (id, moment_id, author_id, target_label, media_label, thumbnail_url, created_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
         WHERE NOT EXISTS (SELECT 1 FROM notifications WHERE moment_id = ?2 AND kind = 'added')",
    )
    .bind(&notif_id)
    .bind(&moment_id)
    .bind(&auth.member.id)
    .bind(&target_label)
    .bind(&media_label)
    .bind(&thumb_url)
    .bind(Utc::now().timestamp())
    .execute(&state.db)
    .await?;
    if added.rows_affected() == 0 {
        return Ok(false);
    }

    // Collect subscribed LINE recipients and whether ntfy is desired.
    let settings: Vec<(Option<String>, i64, i64, i64)> = sqlx::query_as(
        "SELECT m.line_user_id, s.enabled, s.notify_line, s.notify_ntfy
         FROM subscriber_settings s
         JOIN members m ON m.id = s.member_id
         WHERE s.enabled = 1 AND m.retired = 0 AND m.can_login = 1 AND m.id != ?",
    )
    .bind(&auth.member.id)
    .fetch_all(&state.db)
    .await?;

    let mut line_user_ids = Vec::new();
    let mut send_ntfy = false;
    for (line_id, enabled, notify_line, notify_ntfy) in settings {
        if enabled != 0
            && notify_line != 0
            && let Some(uid) = line_id
        {
            line_user_ids.push(uid);
        }
        if enabled != 0 && notify_ntfy != 0 {
            send_ntfy = true;
        }
    }

    let event = MomentCreatedEvent {
        deep_link: format!("{}/?moment={moment_id}", state.config.frontend_origin),
        moment_id,
        author_name: auth.member.short_name.clone(),
        target_label,
        media_label,
        is_video,
        caption,
    };

    state.notifier.spawn_send(
        event,
        NotifyTargets {
            line_user_ids,
            send_ntfy,
        },
    );

    Ok(true)
}

fn content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

async fn load_owned_upload(
    state: &AppState,
    upload_id: &str,
    member_id: &str,
) -> Result<UploadRow, AppError> {
    let upload = sqlx::query_as::<_, UploadRow>("SELECT * FROM uploads WHERE id = ?")
        .bind(upload_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Upload not found".into()))?;
    if upload.member_id != member_id {
        return Err(AppError::Forbidden(
            "Upload belongs to another member".into(),
        ));
    }
    Ok(upload)
}

fn thumb_url(state: &AppState, moment_id: &str) -> String {
    let api = &state.config.api_base_url;
    format!("{api}/api/media/{moment_id}?variant=thumb")
}

pub async fn hydrate_moments(
    state: &AppState,
    rows: Vec<MomentRow>,
) -> Result<Vec<MomentDto>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let members = db::list_members_with_retired(&state.db).await?;
    let member_map: HashMap<String, _> = members.into_iter().map(|m| (m.id.clone(), m)).collect();

    let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let tags: Vec<(String, String)> = sqlx::query_as(
        "SELECT mp.moment_id, mp.member_id FROM moment_people mp
         JOIN members p ON p.id = mp.member_id
         WHERE mp.moment_id IN (SELECT value FROM json_each(?)) AND p.retired = 0
         ORDER BY p.sort_key, p.sort_order, p.id",
    )
    .bind(serde_json::json!(ids).to_string())
    .fetch_all(&state.db)
    .await?;
    let mut people: HashMap<String, Vec<String>> = HashMap::new();
    for (moment_id, member_id) in tags {
        people.entry(moment_id).or_default().push(member_id);
    }

    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let author = member_map.get(&row.author_id);
        let api = &state.config.api_base_url;
        result.push(MomentDto {
            id: row.id.clone(),
            author_id: row.author_id,
            author_name: author.map(|m| m.short_name.clone()).unwrap_or_default(),
            author_avatar: author.map(|m| m.avatar_url.clone()).unwrap_or_default(),
            people: people.remove(&row.id).unwrap_or_default(),
            duration_sec: row.duration_sec,
            title: row.title,
            caption: row.caption,
            // A photo stands in for its own preview.
            has_preview: row.thumb_object_key.is_some() || row.media_type != "video",
            image_url: match row.thumb_object_key.filter(|_| row.media_type == "video") {
                // Browsers keep a preview for a day, and that of a video can come or change later.
                Some(key) => format!(
                    "{}&v={}",
                    thumb_url(state, &row.id),
                    &hex::encode(Sha256::digest(key))[..8]
                ),
                None => thumb_url(state, &row.id),
            },
            media_type: row.media_type,
            media_url: format!("{api}/api/media/{}", row.id),
            screen_url: row
                .screen_object_key
                .map(|_| format!("{api}/api/media/{}?variant=screen", row.id)),
            captured_at: row.captured_at,
            // A post from before the album read dates has the time it was posted in both.
            date_known: !row.date_is_guess && row.captured_at != row.created_at,
            created_at: row.created_at,
            place: row.place,
            latitude: row.latitude,
            longitude: row.longitude,
            camera: row.camera,
        });
    }
    Ok(result)
}
