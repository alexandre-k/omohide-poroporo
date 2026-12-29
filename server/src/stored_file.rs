//! Photos and videos of the album read by the server itself, whole or in stretches.

use axum::{
    body::{Body, to_bytes},
    http::header,
    response::Response,
};
use bytes::Bytes;

use crate::{error::AppError, state::AppState};

pub async fn read_at(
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
pub async fn read(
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
        .map_err(|e| AppError::Storage(format!("reading a stored file failed: {e}")))?;
    Ok(Some(bytes))
}

/// The bytes themselves, also from S3, which sends the family's browsers straight to the file.
pub async fn open(state: &AppState, key: &str, range: Option<&str>) -> Result<Response, AppError> {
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
pub fn content_range(file: &Response) -> Option<(u64, u64)> {
    let value = file.headers().get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (stretch, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, _) = stretch.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}
