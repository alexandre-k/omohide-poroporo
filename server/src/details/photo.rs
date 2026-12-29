//! Exif, which cameras write into JPEG, HEIC, PNG and WebP files.

use super::{Details, Position, unix_time};
use crate::{error::AppError, state::AppState, stored_file::read as read_file};

/// A JPEG keeps its Exif at the start; the others may keep it anywhere.
const HEAD: &str = "bytes=0-262143";
const MAX_HEAD: usize = 256 * 1024;
const MAX_WHOLE_FILE: usize = 40 * 1024 * 1024;
const MAX_CAMERA_CHARS: usize = 60;

pub async fn read(state: &AppState, key: &str, mime_type: &str) -> Result<Details, AppError> {
    let file = if matches!(mime_type, "image/jpeg" | "image/jpg") {
        read_file(state, key, Some(HEAD), MAX_HEAD).await?
    } else {
        read_file(state, key, None, MAX_WHOLE_FILE).await?
    };
    Ok(file.map(|file| details(&file)).unwrap_or_default())
}

/// Nothing for a file without Exif, and as much as can be read of a damaged one.
pub(super) fn details(file: &[u8]) -> Details {
    let Some(tiff) = find_exif(file) else {
        return Details::default();
    };
    let Some(main) = tiff.directory_at(4) else {
        return Details::default();
    };
    let photo = tiff.sub_directory(main, 0x8769);
    let gps = tiff.sub_directory(main, 0x8825);
    // DateTimeOriginal, or DateTimeDigitized, each with its own time zone.
    let taken_at = photo.and_then(|photo| {
        [(0x9003, 0x9011), (0x9004, 0x9012)]
            .into_iter()
            .find_map(|(date, zone)| {
                let zone = tiff.text(photo, zone).filter(|zone| zone.len() == 6);
                let date = tiff.text(photo, date)?;
                unix_time(date.get(..19)?, "%Y:%m:%d %H:%M:%S", zone.as_deref())
                    .or_else(|| unix_time(date.get(..19)?, "%Y:%m:%d %H:%M:%S", None))
            })
    });
    Details {
        taken_at,
        position: gps.and_then(|gps| {
            let latitude = tiff.angle(gps, 1, "S")?;
            let longitude = tiff.angle(gps, 3, "W")?;
            Position::new(latitude, longitude)
        }),
        camera: camera(tiff.text(main, 0x010F), tiff.text(main, 0x0110)),
    }
}

/// `iPhone 15 Pro`, `Canon EOS R6`, `Sony SO-52C`: the maker only where the name needs it.
fn camera(maker: Option<String>, model: Option<String>) -> Option<String> {
    let model = model?;
    let maker = maker.unwrap_or_default();
    let brand = maker.split_whitespace().next().unwrap_or_default();
    let named = brand.is_empty()
        || brand == "Apple"
        || model.to_lowercase().starts_with(&brand.to_lowercase());
    let name = if named {
        model
    } else {
        format!("{brand} {model}")
    };
    Some(name.chars().take(MAX_CAMERA_CHARS).collect())
}

/// Where the Exif block starts: "II*\0" or "MM\0*" right after the name of the block.
fn find_exif(file: &[u8]) -> Option<Tiff<'_>> {
    for (at, start) in file.windows(4).enumerate() {
        let little = start == b"II*\0";
        if !little && start != b"MM\0*" {
            continue;
        }
        let before = &file[..at];
        // JPEG and HEIC, PNG, WebP (with the length in between).
        if before.ends_with(b"Exif\0\0")
            || before.ends_with(b"eXIf")
            || before.len() >= 4 && before[..at - 4].ends_with(b"EXIF")
        {
            let bytes = &file[at..];
            return Some(Tiff { bytes, little });
        }
    }
    None
}

struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl Tiff<'_> {
    fn u16_at(&self, at: usize) -> Option<usize> {
        let b = *self.bytes.get(at..)?.first_chunk()?;
        Some(match self.little {
            true => u16::from_le_bytes(b),
            false => u16::from_be_bytes(b),
        } as usize)
    }

    fn u32_at(&self, at: usize) -> Option<usize> {
        let b = *self.bytes.get(at..)?.first_chunk()?;
        Some(match self.little {
            true => u32::from_le_bytes(b),
            false => u32::from_be_bytes(b),
        } as usize)
    }

    /// The directory whose address stands at `at`.
    fn directory_at(&self, at: usize) -> Option<usize> {
        self.u32_at(at)
    }

    fn sub_directory(&self, directory: usize, tag: usize) -> Option<usize> {
        self.directory_at(self.entry(directory, tag)? + 8)
    }

    fn entry(&self, directory: usize, tag: usize) -> Option<usize> {
        (0..self.u16_at(directory)?)
            .map(|i| directory + 2 + i * 12)
            .find(|&at| self.u16_at(at) == Some(tag))
    }

    fn text(&self, directory: usize, tag: usize) -> Option<String> {
        let entry = self.entry(directory, tag)?;
        let len = self.u32_at(entry + 4)?.min(200);
        let from = match len {
            0..=4 => entry + 8,
            _ => self.u32_at(entry + 8)?,
        };
        let raw = self.bytes.get(from..from.checked_add(len)?)?;
        let raw = raw.split(|&b| b == 0).next()?;
        let text = String::from_utf8_lossy(raw).replace(char::is_control, " ");
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    }

    /// Degrees from the three fractions after `side`, which says which half of the earth.
    fn angle(&self, gps: usize, side: usize, negative: &str) -> Option<f64> {
        let sign = match self.text(gps, side)? {
            side if side.eq_ignore_ascii_case(negative) => -1.0,
            _ => 1.0,
        };
        let at = self.u32_at(self.entry(gps, side + 1)? + 8)?;
        let mut degrees = 0.0;
        for (i, share) in [1.0, 60.0, 3600.0].into_iter().enumerate() {
            let above = self.u32_at(at.checked_add(i * 8)?)? as f64;
            let below = self.u32_at(at + i * 8 + 4)? as f64;
            match (i, below) {
                // Some leave out the seconds as 0/0.
                (1.., 0.0) => {}
                (_, 0.0) => return None,
                _ => degrees += above / below / share,
            }
        }
        Some(sign * degrees)
    }
}
