//! MP4 and MOV files keep the position in small boxes around the picture and sound, or in a track
//! of its own. Those are overwritten where they stand, so nothing moves: a player can still ask
//! for any stretch of the file, and no video is ever copied or held in memory.

use std::ops::Range;

/// Bytes of the file to replace, with `fill` repeated.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    at: Range<u64>,
    fill: [u8; 4],
}

/// Applies the patches to a stretch of the file that starts at `offset`.
pub fn apply(patches: &[Patch], chunk: &mut [u8], offset: u64) {
    let end = offset + chunk.len() as u64;
    for patch in patches {
        for at in patch.at.start.max(offset)..patch.at.end.min(end) {
            chunk[(at - offset) as usize] = patch.fill[((at - patch.at.start) % 4) as usize];
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxHead {
    pub kind: [u8; 4],
    pub size: u64,
    head: u64,
}

impl BoxHead {
    /// The longest a box's head gets.
    pub const MAX_LEN: u64 = 16;

    /// `left`: how many bytes there are from the start of the box to the end of what it is in.
    pub fn read(bytes: &[u8], left: u64) -> Option<Self> {
        let kind = *bytes.get(4..)?.first_chunk()?;
        let (size, head) = match u32_at(bytes, 0)? {
            0 => (left, 8),
            1 => (u64_at(bytes, 8)?, 16),
            size => (size.into(), 8),
        };
        (size >= head && size <= left).then_some(Self { kind, size, head })
    }

    /// Turns the box into empty space, which players skip.
    pub fn blank(&self, at: u64) -> [Patch; 2] {
        [
            Patch {
                at: at + 4..at + 8,
                fill: *b"free",
            },
            Patch {
                at: at + self.head..at + self.size,
                fill: [0; 4],
            },
        ]
    }

    /// Whether a box outside `moov` belongs to the picture and sound.
    pub fn is_needed(&self) -> bool {
        matches!(
            &self.kind,
            b"ftyp" | b"styp" | b"mdat" | b"wide" | b"moof" | b"mfra" | b"sidx"
        )
    }
}

/// What to overwrite because of `moov`, the box that describes the tracks. `at`: where it stands
/// in the file. None: it is damaged or of a kind that cannot be cleaned.
pub fn patches_for_moov(moov: &[u8], at: u64) -> Option<Vec<Patch>> {
    let mut patches = Vec::new();
    let mut lost_track = false;
    let boxes = children(moov, at)?;
    for (child, child_at, bytes) in &boxes {
        match &child.kind {
            b"mvhd" => patches.push(times(bytes, *child_at)?),
            b"mvex" | b"iods" => {}
            b"trak" if is_picture_or_sound(bytes)? => {
                for (part, part_at, bytes) in children(bytes, *child_at)? {
                    match &part.kind {
                        b"tkhd" => patches.push(times(bytes, part_at)?),
                        b"edts" | b"tref" | b"tapt" => {}
                        b"mdia" => {
                            for (part, part_at, bytes) in children(bytes, part_at)? {
                                match &part.kind {
                                    b"mdhd" => patches.push(times(bytes, part_at)?),
                                    b"hdlr" | b"minf" | b"elng" => {}
                                    _ => patches.extend(part.blank(part_at)),
                                }
                            }
                        }
                        _ => patches.extend(part.blank(part_at)),
                    }
                }
            }
            kind => {
                if kind == b"trak" {
                    lost_track = true;
                    patches.extend(samples(bytes)?);
                }
                patches.extend(child.blank(*child_at));
            }
        }
    }
    // The samples of a file in fragments are listed outside `moov`.
    let in_fragments = boxes.iter().any(|(child, ..)| &child.kind == b"mvex");
    (!(lost_track && in_fragments)).then_some(patches)
}

/// When it was filmed and changed, the first two numbers in `mvhd`, `tkhd` and `mdhd`.
fn times(header: &[u8], at: u64) -> Option<Patch> {
    let len = if *header.get(8)? == 1 { 16 } else { 8 };
    (header.len() >= 12 + len).then_some(Patch {
        at: at + 12..at + 12 + len as u64,
        fill: [0; 4],
    })
}

/// The boxes inside a box that starts at `at`, each with its place and all its bytes.
fn children(parent: &[u8], at: u64) -> Option<Vec<(BoxHead, u64, &[u8])>> {
    let mut pos = BoxHead::read(parent, parent.len() as u64)?.head as usize;
    let mut found = Vec::new();
    while pos < parent.len() {
        // QuickTime ends some lists with four zero bytes.
        if parent[pos..] == [0; 4] {
            break;
        }
        let left = &parent[pos..];
        let child = BoxHead::read(left, left.len() as u64)?;
        found.push((child, at + pos as u64, &left[..child.size as usize]));
        pos += child.size as usize;
    }
    Some(found)
}

/// The content of the box at the end of `path`.
fn content<'a>(parent: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    let mut bytes = parent;
    for kind in path {
        let inside = children(bytes, 0)?;
        bytes = inside.iter().find(|(child, ..)| child.kind == **kind)?.2;
    }
    bytes.get(BoxHead::read(bytes, bytes.len() as u64)?.head as usize..)
}

fn is_picture_or_sound(trak: &[u8]) -> Option<bool> {
    let handler = content(trak, &[b"mdia", b"hdlr"])?.get(8..12)?;
    Some(matches!(handler, b"vide" | b"soun"))
}

/// Where the content of a track lies in the file, overwritten with zeros.
fn samples(trak: &[u8]) -> Option<Vec<Patch>> {
    let table = |kind| content(trak, &[b"mdia", b"minf", b"stbl", kind]);
    let sizes = table(b"stsz")?;
    let runs = table(b"stsc")?;
    let (chunks, width) = match table(b"stco") {
        Some(chunks) => (chunks, 4),
        None => (table(b"co64")?, 8),
    };
    let same_size = u64::from(u32_at(sizes, 4)?);
    let runs: Vec<(u64, u64)> = (0..u32_at(runs, 4)? as usize)
        .map(|i| {
            let first_chunk = u32_at(runs, 8 + i * 12)?;
            let samples = u32_at(runs, 12 + i * 12)?;
            Some((first_chunk.into(), samples.into()))
        })
        .collect::<Option<_>>()?;

    let mut patches = Vec::new();
    let mut run = 0;
    let mut sample = 0u64;
    for i in 0..u64::from(u32_at(chunks, 4)?) {
        let at = 8 + i as usize * width;
        let start = if width == 4 {
            u32_at(chunks, at)?.into()
        } else {
            u64_at(chunks, at)?
        };
        while runs.get(run + 1).is_some_and(|(first, _)| *first <= i + 1) {
            run += 1;
        }
        let count = runs.get(run)?.1;
        let len = if same_size > 0 {
            count.checked_mul(same_size)?
        } else {
            let mut len = 0;
            for s in sample..sample.checked_add(count)? {
                len += u64::from(u32_at(sizes, 12 + s as usize * 4)?);
            }
            len
        };
        sample += count;
        patches.push(Patch {
            at: start..start.checked_add(len)?,
            fill: [0; 4],
        });
    }
    Some(patches)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// Films as phones write them, for the tests here and those of the routes.
#[cfg(test)]
pub mod sample {
    pub fn boxed(kind: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
        let content = content.concat();
        let size = (content.len() as u32 + 8).to_be_bytes();
        [&size, &kind[..], &content].concat()
    }

    fn numbers(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    fn track(handler: &[u8; 4], sizes: &[u32], chunks: &[u32], extra: &[u8]) -> Vec<u8> {
        let handler = boxed(b"hdlr", &[&[0; 8], handler, &[0; 12]]);
        // Two samples in the first chunk, one in each later one.
        let stbl = boxed(
            b"stbl",
            &[
                &boxed(
                    b"stsz",
                    &[&numbers(&[0, 0, sizes.len() as u32]), &numbers(sizes)],
                ),
                &boxed(b"stsc", &[&numbers(&[0, 2, 1, 2, 1, 2, 1, 1])]),
                &boxed(
                    b"stco",
                    &[&numbers(&[0, chunks.len() as u32]), &numbers(chunks)],
                ),
            ],
        );
        let mdia = boxed(
            b"mdia",
            &[
                &boxed(b"mdhd", &[&[0; 4], b"SECRET!!"]),
                &handler,
                &boxed(b"minf", &[&stbl]),
            ],
        );
        boxed(
            b"trak",
            &[
                &boxed(b"tkhd", &[&[1, 0, 0, 0], b"SECRET!!SECRET!!", b"track"]),
                &mdia,
                extra,
            ],
        )
    }

    /// A film whose time and position stand in every place phones and action cameras put them.
    pub fn film() -> Vec<u8> {
        let start = boxed(b"ftyp", &[b"qt  "]);
        let at = start.len() as u32 + 8;
        let mdat = boxed(b"mdat", &[b"PICTURE1", b"SECRET", b"PICTURE2", b"SECRET"]);
        let place = |n| {
            boxed(
                b"udta",
                &[&boxed(b"\xA9xyz", &[format!("SECRET{n}").as_bytes()])],
            )
        };
        let moov = boxed(
            b"moov",
            &[
                &boxed(b"mvhd", &[&[0; 4], b"SECRET!!", b"movie"]),
                &track(b"vide", &[4, 4, 8], &[at, at + 14], &place(1)),
                &track(b"meta", &[2, 4, 6], &[at + 8, at + 22], b""),
                &boxed(b"meta", &[b"SECRET2"]),
                &place(3),
                &[0; 4],
            ],
        );
        [start, mdat, moov, boxed(b"uuid", &[b"SECRET4"])].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::{sample::*, *};

    fn patches(file: &[u8]) -> Option<Vec<Patch>> {
        let mut patches = Vec::new();
        let mut at = 0;
        while at < file.len() {
            let head = BoxHead::read(&file[at..], (file.len() - at) as u64)?;
            let bytes = &file[at..at + head.size as usize];
            if &head.kind == b"moov" {
                patches.extend(patches_for_moov(bytes, at as u64)?);
            } else if !head.is_needed() {
                patches.extend(head.blank(at as u64));
            }
            at += bytes.len();
        }
        Some(patches)
    }

    #[test]
    fn a_film_keeps_its_shape_and_loses_its_position() {
        let film = film();
        let patches = patches(&film).unwrap();
        let mut clean = film.clone();
        apply(&patches, &mut clean, 0);

        assert_eq!(clean.len(), film.len());
        let text = String::from_utf8_lossy(&clean);
        assert!(!text.contains("SECRET") && !text.contains("xyz"), "{text}");
        for kept in ["PICTURE1", "PICTURE2", "movie", "track", "vide"] {
            assert!(text.contains(kept), "{kept} is gone: {text}");
        }
        assert_eq!(self::patches(&clean).unwrap().len(), 2 * 5 + 3);

        // Whatever stretches a player asks for, they add up to the same file.
        for len in [1, 3, 7, 50] {
            let mut pieces = film.clone();
            for (i, piece) in pieces.chunks_mut(len).enumerate() {
                apply(&patches, piece, (i * len) as u64);
            }
            assert_eq!(pieces, clean, "in pieces of {len}");
        }
    }

    #[test]
    fn a_damaged_film_is_refused() {
        let film = film();
        for len in 1..film.len() {
            // Never panics. Only a cut between two boxes can leave something readable.
            let _ = patches(&film[..len]);
        }
        assert!(patches(b"\x1A\x45\xDF\xA3 a webm film").is_none());
        assert!(patches_for_moov(&boxed(b"moov", &[&boxed(b"trak", &[])]), 0).is_none());
    }
}
