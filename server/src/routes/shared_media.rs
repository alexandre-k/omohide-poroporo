//! The photos and videos behind a share link, without the data that says where they were taken.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    body::{Body, to_bytes},
    http::{HeaderMap, HeaderValue, header},
    response::Response,
};
use axum_extra::extract::cookie::CookieJar;
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use tokio::sync::Semaphore;

use crate::{
    db::MomentRow,
    error::AppError,
    state::AppState,
    without_metadata::{
        photo::{self, CleanPhoto},
        video::{self, BoxHead, Patch},
    },
};

use super::shares::ShareLink;

const MAX_PHOTO_BYTES: usize = 40 * 1024 * 1024;
/// The description of a video, not the video: a few hundred bytes for each second.
const MAX_MOOV_BYTES: u64 = 16 * 1024 * 1024;
/// Phones write four or five. Each one costs a request.
const MAX_BOXES: usize = 40;

/// Whole photos are held in memory, and the server has little of it.
static LARGE_READS: Semaphore = Semaphore::const_new(2);

/// What to overwrite in each video, by object key. Players ask for a video in many stretches.
#[derive(Default)]
pub struct CleanedVideos(Mutex<HashMap<String, Arc<Vec<Patch>>>>);

pub async fn get(
    state: &AppState,
    jar: &CookieJar,
    token: &str,
    moment_id: &str,
    thumb: bool,
    headers: &HeaderMap,
) -> Result<Response, AppError> {
    let not_shared = || AppError::NotFound("この写真は見つかりません。".into());
    let link = ShareLink::open(state, jar, token).await?;
    if !link.covers(state, moment_id).await? {
        return Err(not_shared());
    }
    let moment: MomentRow = sqlx::query_as("SELECT * FROM moments WHERE id = ?")
        .bind(moment_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(not_shared)?;

    let response = if moment.media_type == "video" && !thumb {
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        video(state, &moment, range).await
    } else {
        picture(state, &moment, thumb).await
    };
    let mut response = response.map_err(|e| match e {
        // The details name files in the family's Drive.
        AppError::Storage(e) | AppError::External(e) => AppError::Internal(anyhow::anyhow!(e)),
        e => e,
    })?;
    let headers = response.headers_mut();
    // Short, so that a link that ended does not live on in the browser.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=600"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// The preview or the whole photo. Each stands in for the other when it is missing or, like
/// HEIC, of a kind that cannot be cleaned.
async fn picture(state: &AppState, moment: &MomentRow, thumb: bool) -> Result<Response, AppError> {
    let preview = moment.thumb_object_key.as_deref();
    let original = (moment.media_type == "photo").then_some(moment.object_key.as_str());
    let keys = if thumb {
        [preview, original]
    } else {
        [original, preview]
    };
    for key in keys.into_iter().flatten() {
        let _permit = match Some(key) == original {
            true => LARGE_READS.acquire().await.ok(),
            false => None,
        };
        let file = read(state, key, None, MAX_PHOTO_BYTES).await?;
        let clean = file.and_then(|file| photo::clean(&file));
        if let Some(CleanPhoto { mime, parts }) = clean {
            let len: usize = parts.iter().map(Bytes::len).sum();
            let parts = parts.into_iter().map(Ok::<_, std::io::Error>);
            return Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::CONTENT_LENGTH, len)
                .body(Body::from_stream(stream::iter(parts)))
                .map_err(|e| AppError::Internal(e.into()));
        }
    }
    Err(AppError::NotFound("この写真は表示できません。".into()))
}

async fn video(
    state: &AppState,
    moment: &MomentRow,
    range: Option<&str>,
) -> Result<Response, AppError> {
    let key = &moment.object_key;
    let known = state.cleaned_videos.0.lock().unwrap().get(key).cloned();
    let patches = match known {
        Some(patches) => patches,
        None => {
            let patches = find_patches(state, key).await?.ok_or_else(|| {
                AppError::NotFound("この動画は共有リンクでは再生できません。".into())
            })?;
            let patches = Arc::new(patches);
            let mut videos = state.cleaned_videos.0.lock().unwrap();
            if videos.len() >= 100 {
                videos.clear();
            }
            videos.insert(key.clone(), patches.clone());
            patches
        }
    };

    let file = open(state, key, range).await?;
    let mut response = Response::builder().status(file.status());
    let mime = Some(moment.mime_type.as_str()).filter(|mime| mime.starts_with("video/"));
    response = response
        .header(header::CONTENT_TYPE, mime.unwrap_or("video/mp4"))
        .header(header::ACCEPT_RANGES, "bytes");
    for name in [header::CONTENT_LENGTH, header::CONTENT_RANGE] {
        if let Some(value) = file.headers().get(&name) {
            response = response.header(name, value);
        }
    }
    let mut offset = content_range(&file).map_or(0, |(start, _)| start);
    let stream = file.into_body().into_data_stream().map(move |chunk| {
        let mut chunk = chunk?.to_vec();
        video::apply(&patches, &mut chunk, offset);
        offset += chunk.len() as u64;
        Ok::<_, axum::Error>(chunk)
    });
    response
        .body(Body::from_stream(stream))
        .map_err(|e| AppError::Internal(e.into()))
}

/// Goes through the file from box to box, reading only their heads and the description of the
/// tracks. None: not an MP4 or MOV, or one that cannot be cleaned.
async fn find_patches(state: &AppState, key: &str) -> Result<Option<Vec<Patch>>, AppError> {
    let first = open(state, key, Some("bytes=0-0")).await?;
    let Some((_, total)) = content_range(&first) else {
        return Ok(None);
    };
    let mut patches = Vec::new();
    let mut found_moov = false;
    let mut at = 0;
    for _ in 0..MAX_BOXES {
        if at == total {
            return Ok(found_moov.then_some(patches));
        }
        let head = read_at(state, key, at, BoxHead::MAX_LEN.min(total - at)).await?;
        let Some(head) = head.and_then(|bytes| BoxHead::read(&bytes, total - at)) else {
            return Ok(None);
        };
        if &head.kind == b"moov" {
            if head.size > MAX_MOOV_BYTES {
                return Ok(None);
            }
            let _permit = LARGE_READS.acquire().await.ok();
            let moov = read_at(state, key, at, head.size).await?;
            let Some(found) = moov.and_then(|moov| video::patches_for_moov(&moov, at)) else {
                return Ok(None);
            };
            patches.extend(found);
            found_moov = true;
        } else if !head.is_needed() {
            patches.extend(head.blank(at));
        }
        at += head.size;
    }
    Ok(None)
}

async fn read_at(
    state: &AppState,
    key: &str,
    at: u64,
    len: u64,
) -> Result<Option<Bytes>, AppError> {
    let range = format!("bytes={at}-{}", at + len - 1);
    let bytes = read(state, key, Some(&range), len as usize).await?;
    Ok(bytes.filter(|bytes| bytes.len() as u64 == len))
}

/// None: longer than `max`.
async fn read(
    state: &AppState,
    key: &str,
    range: Option<&str>,
    max: usize,
) -> Result<Option<Bytes>, AppError> {
    let file = open(state, key, range).await?;
    let len = file.headers().get(header::CONTENT_LENGTH);
    let len: Option<usize> = len.and_then(|v| v.to_str().ok()?.parse().ok());
    if len.is_some_and(|len| len > max) {
        return Ok(None);
    }
    let bytes = to_bytes(file.into_body(), max)
        .await
        .map_err(|e| AppError::Storage(format!("reading a shared file failed: {e}")))?;
    Ok(Some(bytes))
}

/// The bytes themselves, also from S3, which sends the family's browsers straight to the file.
async fn open(state: &AppState, key: &str, range: Option<&str>) -> Result<Response, AppError> {
    let answer = state
        .storage
        .read_object_response(key, "", range, None)
        .await?;
    let Some(url) = answer.headers().get(header::LOCATION) else {
        return Ok(answer);
    };
    let failed = |e| AppError::Storage(format!("S3 download failed: {e}"));
    let url = url.to_str().unwrap_or_default();
    let mut request = state.http.get(url);
    if let Some(range) = range {
        request = request.header(header::RANGE, range);
    }
    let file = request.send().await.and_then(|r| r.error_for_status());
    let file = file.map_err(|e| failed(e.without_url()))?;
    Ok(axum::http::Response::from(file).map(Body::new))
}

/// Start and total length from `Content-Range: bytes 0-9/100`.
fn content_range(file: &Response) -> Option<(u64, u64)> {
    let value = file.headers().get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (stretch, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, _) = stretch.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}
