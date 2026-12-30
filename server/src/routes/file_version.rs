//! Lets a browser keep what it has. It names the version of a photo or video that it holds, and
//! when that is still the right one, the answer is a few bytes and storage is not asked at all.
//! Whether it may still see the file is checked first, every time.

use axum::{
    body::Body,
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::Response,
};
use sha2::{Digest, Sha256};

/// An entity tag, with its quotes.
pub struct FileVersion(String);

impl FileVersion {
    /// `parts`: everything that decides which bytes are sent.
    pub fn new(parts: &[&str]) -> Self {
        let mut hash = Sha256::new();
        for part in parts {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        Self(format!("\"{}\"", &hex::encode(hash.finalize())[..24]))
    }

    /// The answer for a browser that has this version already.
    pub fn unchanged(&self, headers: &HeaderMap, caching: &'static str) -> Option<Response> {
        // A proxy that packs an answer marks its tag as weak. The bytes are still the same.
        let known = text(headers, header::IF_NONE_MATCH)?
            .split(',')
            .any(|tag| tag.trim().trim_start_matches("W/") == self.0);
        if !known {
            return None;
        }
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(caching));
        self.mark(&mut response);
        Some(response)
    }

    /// The part of the file that was asked for. None is the whole file: also when the browser wants
    /// to go on with another version, whose parts would not fit together.
    pub fn range<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        let fits = match headers.get(header::IF_RANGE) {
            Some(tag) => tag.as_bytes() == self.0.as_bytes(),
            None => true,
        };
        text(headers, header::RANGE).filter(|_| fits)
    }

    pub fn mark(&self, response: &mut Response) {
        if let Ok(tag) = HeaderValue::from_str(&self.0) {
            response.headers_mut().insert(header::ETAG, tag);
        }
    }
}

fn text(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}
