//! The description of an MP4 or MOV: when it was filmed and, from most phones, where.

use super::{Details, Position, unix_time};
use crate::{
    error::AppError,
    state::AppState,
    stored_file::{content_range, open, read_at},
    without_metadata::video::BoxHead,
};

const MAX_MOOV_BYTES: u64 = 20 * 1024 * 1024;
const MAX_BOXES: usize = 40;
/// MP4 and MOV count from 1904.
const SECONDS_1904_TO_1970: i64 = 2_082_844_800;

/// Goes from box to box, without reading the pictures and the sound in between.
pub async fn read(state: &AppState, key: &str) -> Result<Details, AppError> {
    let first = open(state, key, Some("bytes=0-0")).await?;
    let Some((_, total)) = content_range(&first) else {
        return Ok(Details::default());
    };
    let mut at = 0;
    for _ in 0..MAX_BOXES {
        if at >= total {
            break;
        }
        let head = read_at(state, key, at, BoxHead::MAX_LEN.min(total - at)).await?;
        let Some(head) = head.and_then(|bytes| BoxHead::read(&bytes, total - at)) else {
            break;
        };
        if &head.kind == b"moov" {
            if head.size > MAX_MOOV_BYTES {
                break;
            }
            let moov = read_at(state, key, at, head.size).await?;
            return Ok(moov.map(|moov| details(&moov)).unwrap_or_default());
        }
        at += head.size;
    }
    Ok(Details::default())
}

pub(super) fn details(moov: &[u8]) -> Details {
    // iPhones write the local time in words. The number can be when the video was converted.
    let written = moov.windows(24).find_map(written_time);
    Details {
        taken_at: written.or_else(|| counted_time(moov)),
        position: (0..moov.len()).find_map(|at| position(&moov[at..])),
        camera: None,
    }
}

/// `2024-08-03T15:20:11+0900`
fn written_time(at: &[u8]) -> Option<i64> {
    if at[4] != b'-' || at[10] != b'T' {
        return None;
    }
    let zone = match at[19] {
        b'Z' => "+0000",
        b'+' | b'-' => std::str::from_utf8(&at[19..]).ok()?,
        _ => return None,
    };
    let local = std::str::from_utf8(&at[..19]).ok()?;
    unix_time(local, "%Y-%m-%dT%H:%M:%S", Some(zone))
}

fn counted_time(moov: &[u8]) -> Option<i64> {
    let at = moov.windows(4).position(|w| w == b"mvhd")? + 4;
    let header = moov.get(at..)?;
    let since_1904 = if header.first() == Some(&1) {
        i64::from_be_bytes(*header.get(4..)?.first_chunk()?)
    } else {
        u32::from_be_bytes(*header.get(4..)?.first_chunk()?).into()
    };
    since_1904.checked_sub(SECONDS_1904_TO_1970)
}

/// `+35.0116+135.7681+050.000/`, as iPhones and Android phones write it.
fn position(text: &[u8]) -> Option<Position> {
    if !matches!(text.first(), Some(b'+' | b'-')) {
        return None;
    }
    let (latitude, rest) = signed_number(text, 2)?;
    let (longitude, rest) = signed_number(rest, 3)?;
    // More digits, or the end of it.
    matches!(rest.first(), Some(b'+' | b'-' | b'/'))
        .then(|| Position::new(latitude, longitude))
        .flatten()
}

/// A sign, `digits` digits, a point and more digits.
fn signed_number(text: &[u8], digits: usize) -> Option<(f64, &[u8])> {
    let whole = text.get(1..=digits)?;
    if !matches!(text[0], b'+' | b'-')
        || !whole.iter().all(u8::is_ascii_digit)
        || text.get(digits + 1) != Some(&b'.')
    {
        return None;
    }
    let after = &text[digits + 2..];
    let len = after.iter().take_while(|b| b.is_ascii_digit()).count();
    let (number, rest) = text.split_at(digits + 2 + len);
    let number = std::str::from_utf8(number).ok()?.parse().ok()?;
    Some((number, rest))
}
