//! Copies the parts of a file that make up the picture, by name. Everything else stays out: Exif,
//! XMP, comments, embedded previews, and what phones append after the picture (a short video).

use bytes::Bytes;

pub struct CleanPhoto {
    pub mime: &'static str,
    pub parts: Vec<Bytes>,
}

/// None: not a JPEG, PNG or WebP, or a damaged one.
pub fn clean(file: &Bytes) -> Option<CleanPhoto> {
    let (mime, parts) = if file.starts_with(&[0xFF, 0xD8]) {
        ("image/jpeg", jpeg(file)?)
    } else if file.starts_with(PNG_SIGNATURE) {
        ("image/png", png(file)?)
    } else if file.starts_with(b"RIFF") && file.get(8..12)? == b"WEBP" {
        ("image/webp", webp(file)?)
    } else {
        return None;
    };
    Some(CleanPhoto { mime, parts })
}

fn slice(file: &Bytes, start: usize, len: usize) -> Option<Bytes> {
    let end = start.checked_add(len)?;
    (end <= file.len()).then(|| file.slice(start..end))
}

fn jpeg(file: &Bytes) -> Option<Vec<Bytes>> {
    const END: Bytes = Bytes::from_static(&[0xFF, 0xD9]);
    let mut parts = vec![file.slice(..2)];
    let mut pos = 2;
    let mut seen_picture = false;
    loop {
        if seen_picture && pos == file.len() {
            // Cut off early. Browsers show what is there.
            parts.push(END);
            return Some(parts);
        }
        let &[0xFF, marker] = file.get(pos..pos + 2)? else {
            return None;
        };
        match marker {
            0xFF => {
                pos += 1;
                continue;
            }
            0xD9 => {
                parts.push(END);
                return Some(parts);
            }
            _ => {}
        }
        let len = u16::from_be_bytes(*file.get(pos + 2..)?.first_chunk()?) as usize;
        let segment = slice(file, pos, 2 + len)?;
        let content = segment.get(4..)?;
        pos += segment.len();
        match marker {
            // How the phone was held, or the picture would lie on its side.
            0xE1 => parts.extend(orientation(content).map(orientation_segment)),
            0xE0 if !content.starts_with(b"JFIF\0") => {}
            0xE2 if !content.starts_with(b"ICC_PROFILE\0") => {}
            0xEE if !content.starts_with(b"Adobe") => {}
            0xE3..=0xED | 0xEF | 0xFE => {}
            _ => parts.push(segment),
        }
        if marker == 0xDA {
            seen_picture = true;
            // The compressed picture runs to the next marker; FF 00 and the restarts belong to it.
            let len = file[pos..]
                .windows(2)
                .position(|w| w[0] == 0xFF && !matches!(w[1], 0x00 | 0xD0..=0xD7 | 0xFF))
                .unwrap_or(file.len() - pos);
            parts.push(file.slice(pos..pos + len));
            pos += len;
        }
    }
}

/// The Exif orientation, unless it is missing or the normal one.
fn orientation(app1: &[u8]) -> Option<u8> {
    let tiff = app1.strip_prefix(b"Exif\0\0")?;
    let little = tiff.starts_with(b"II");
    let u16_at = |at: usize| {
        let b = *tiff.get(at..)?.first_chunk()?;
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let u32_at = |at: usize| {
        let b = *tiff.get(at..)?.first_chunk()?;
        Some(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let directory = u32_at(4)? as usize;
    let entries = u16_at(directory)? as usize;
    let entry = (0..entries)
        .map(|i| directory + 2 + i * 12)
        .find(|&at| u16_at(at) == Some(0x0112))?;
    u8::try_from(u16_at(entry + 8)?)
        .ok()
        .filter(|v| (2..=8).contains(v))
}

/// An Exif block that holds the orientation and nothing else.
fn orientation_segment(value: u8) -> Bytes {
    let mut segment = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01".to_vec();
    segment.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, value, 0, 0, 0, 0, 0, 0]);
    segment.into()
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn png(file: &Bytes) -> Option<Vec<Bytes>> {
    let mut parts = vec![file.slice(..PNG_SIGNATURE.len())];
    let mut pos = PNG_SIGNATURE.len();
    loop {
        let len = u32::from_be_bytes(*file.get(pos..)?.first_chunk()?) as usize;
        let chunk = slice(file, pos, len.checked_add(12)?)?;
        pos += chunk.len();
        match &chunk[4..8] {
            b"IEND" => {
                parts.push(chunk);
                return Some(parts);
            }
            b"IHDR" | b"PLTE" | b"IDAT" | b"tRNS" | b"gAMA" | b"cHRM" | b"sRGB" | b"iCCP"
            | b"cICP" | b"sBIT" | b"bKGD" | b"pHYs" | b"acTL" | b"fcTL" | b"fdAT" => {
                parts.push(chunk);
            }
            _ => {}
        }
    }
}

fn webp(file: &Bytes) -> Option<Vec<Bytes>> {
    const HAS_EXIF_OR_XMP: u8 = 0b1100;
    let mut parts = Vec::new();
    let mut pos = 12;
    while pos < file.len() {
        let len = u32::from_le_bytes(*file.get(pos + 4..)?.first_chunk()?) as usize;
        let chunk = slice(file, pos, len.checked_add(8 + len % 2)?)?;
        pos += chunk.len();
        match &chunk[..4] {
            b"VP8X" => {
                let mut header = chunk.to_vec();
                *header.get_mut(8)? &= !HAS_EXIF_OR_XMP;
                parts.push(header.into());
            }
            b"VP8 " | b"VP8L" | b"ALPH" | b"ANIM" | b"ANMF" | b"ICCP" => parts.push(chunk),
            _ => {}
        }
    }
    let size: usize = parts.iter().map(Bytes::len).sum();
    let mut header = b"RIFF".to_vec();
    header.extend(u32::try_from(size + 4).ok()?.to_le_bytes());
    header.extend(b"WEBP");
    parts.insert(0, header.into());
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(file: Vec<u8>) -> Option<Vec<u8>> {
        clean(&file.into()).map(|photo| photo.parts.concat())
    }

    fn segment(marker: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, marker];
        out.extend((content.len() as u16 + 2).to_be_bytes());
        out.extend(content);
        out
    }

    /// Exif as a phone writes it: the orientation next to a pointer to the position.
    fn phone_exif(orientation: u8) -> Vec<u8> {
        let mut exif = b"Exif\0\0II\x2A\0\x08\0\0\0\x02\0".to_vec();
        exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, orientation, 0, 0, 0]);
        exif.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0, 0, 0, 0, 0]);
        exif.extend(b"GPS-SECRET");
        exif
    }

    #[test]
    fn a_jpeg_keeps_the_picture_and_how_it_was_held_and_nothing_else() {
        let jfif = segment(0xE0, b"JFIF\0\x01\x01");
        let color = segment(0xE2, b"ICC_PROFILE\0\x01\x01profile");
        let table = segment(0xDB, b"\xFF\xD9 inside a table");
        let scan = [
            segment(0xDA, b"head"),
            b"\x01\xFF\x00\x02\xFF\xD0\x03".to_vec(),
        ]
        .concat();
        let secrets = [
            segment(0xE1, &phone_exif(6)),
            segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0SECRET"),
            segment(0xE2, b"MPF\0SECRET"),
            segment(0xED, b"Photoshop SECRET"),
            segment(0xFE, b"SECRET"),
        ]
        .concat();
        let file = [
            &[0xFF, 0xD8][..],
            &jfif,
            &secrets,
            &color,
            &table,
            &scan,
            &table,
            &scan,
            &[0xFF, 0xD9],
            b"ftypmp42 SECRET motion photo",
        ]
        .concat();

        let kept = [
            &[0xFF, 0xD8][..],
            &jfif,
            &orientation_segment(6),
            &color,
            &table,
            &scan,
            &table,
            &scan,
            &[0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(cleaned(file).unwrap(), kept);
        assert_eq!(orientation(&orientation_segment(6)[4..]), Some(6));
        assert_eq!(orientation(&phone_exif(1)), None);
    }

    #[test]
    fn a_png_loses_its_texts() {
        let chunk = |name: &[u8], data: &[u8]| {
            [&(data.len() as u32).to_be_bytes(), name, data, b"crc!"].concat()
        };
        let [head, data, end] = [
            chunk(b"IHDR", b"size"),
            chunk(b"IDAT", b"pixels"),
            chunk(b"IEND", b""),
        ];
        let file = [
            PNG_SIGNATURE,
            &head,
            &chunk(b"eXIf", b"SECRET"),
            &chunk(b"iTXt", b"SECRET"),
            &data,
            &end,
            b"SECRET",
        ]
        .concat();
        assert_eq!(
            cleaned(file).unwrap(),
            [PNG_SIGNATURE, &head, &data, &end].concat()
        );
    }

    #[test]
    fn a_webp_loses_its_exif_and_says_so() {
        let chunk = |name: &[u8], data: &[u8]| {
            let pad = &b"\0"[..data.len() % 2];
            [name, &(data.len() as u32).to_le_bytes(), data, pad].concat()
        };
        let riff = |chunks: &[u8]| {
            let size = (chunks.len() as u32 + 4).to_le_bytes();
            [b"RIFF", &size[..], b"WEBP", chunks].concat()
        };
        let file = riff(
            &[
                chunk(b"VP8X", &[0b10_1100, 0, 0, 0]),
                chunk(b"VP8 ", b"odd"),
                chunk(b"EXIF", b"SECRET"),
                chunk(b"XMP ", b"SECRET"),
            ]
            .concat(),
        );
        let kept = [
            chunk(b"VP8X", &[0b10_0000, 0, 0, 0]),
            chunk(b"VP8 ", b"odd"),
        ]
        .concat();
        assert_eq!(cleaned(file).unwrap(), riff(&kept));
    }

    #[test]
    fn what_is_not_understood_is_refused() {
        for file in [
            &b"\0\0\0\x18ftypheic SECRET"[..],
            b"GIF89a SECRET",
            b"<svg>SECRET</svg>",
            b"",
            b"\xFF\xD8\xFF",
            b"\xFF\xD8\xFF\xE1\xFF\xFFcut off",
            b"\xFF\xD8\xFF\xE1\0\0",
            b"\x89PNG\r\n\x1a\n\xFF\xFF\xFF\xFFIDAT",
            b"RIFF\0\0\0\0WEBPVP8 \xFF\xFF\xFF\xFF",
        ] {
            assert!(cleaned(file.to_vec()).is_none(), "{file:?}");
        }
    }
}
