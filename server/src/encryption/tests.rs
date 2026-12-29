use std::io::{Read, Write};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use futures_util::{TryStreamExt, stream};
use sha2::{Digest, Sha256};

use super::{
    Keyring, Seal,
    pieces::{self, PIECE, Stretch},
};

/// Made for these tests with `age-keygen`, and used nowhere else.
pub const TEST_KEY: &str =
    "AGE-SECRET-KEY-1F5EZ69RUMCE8M60ZWUJVHQ88HVG3UYRXTXQM8JMDNRUUN7G935JQEVEDN8";

const SIZES: [usize; 8] = [
    0,
    1,
    PIECE - 1,
    PIECE,
    PIECE + 1,
    3 * PIECE,
    3 * PIECE + 100,
    5 * PIECE - 16,
];

#[allow(deprecated)]
pub fn new_key() -> String {
    use age::secrecy::ExposeSecret;
    let key = age::x25519::Identity::generate().to_string();
    key.expose_secret().to_string()
}

pub fn content(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i % 251) as u8).collect()
}

/// As bytes arrive from the network: in parts of any size.
fn parts(
    data: &[u8],
    size: usize,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Send + Unpin + use<> {
    let parts: Vec<_> = data
        .chunks(size)
        .map(|c| Ok(Bytes::copy_from_slice(c)))
        .collect();
    stream::iter(parts)
}

async fn joined<E: std::fmt::Debug>(
    stream: impl futures_util::Stream<Item = Result<Bytes, E>>,
) -> Result<Vec<u8>, E> {
    stream
        .try_fold(Vec::new(), |mut all, part| async move {
            all.extend_from_slice(&part);
            Ok(all)
        })
        .await
}

async fn sealed(seal: &Seal, plain: &[u8]) -> Vec<u8> {
    joined(pieces::seal(seal, parts(plain, 10_000)))
        .await
        .unwrap()
}

async fn opened(
    seal: &Seal,
    file: &[u8],
    range: std::ops::Range<u64>,
    size: u64,
) -> std::io::Result<Vec<u8>> {
    let stretch = Stretch::new(range, size);
    let at = stretch.sealed();
    let body = &file[seal.header.len()..];
    let end = (at.end as usize).min(body.len());
    joined(stretch.open(&seal.key, parts(&body[at.start as usize..end], 7_777))).await
}

#[tokio::test]
#[allow(deprecated)]
async fn the_age_library_opens_what_is_made_here() {
    for key in [TEST_KEY.to_string(), {
        use age::secrecy::ExposeSecret;
        age::pq::Identity::generate()
            .to_string()
            .expose_secret()
            .to_string()
    }] {
        let keys = Keyring::parse(&key).unwrap();
        let identity: Box<dyn age::Identity> = match key.parse::<age::x25519::Identity>() {
            Ok(classic) => Box::new(classic),
            Err(_) => Box::new(key.parse::<age::pq::Identity>().unwrap()),
        };
        for size in SIZES {
            let plain = content(size);
            let seal = keys.seal().unwrap();
            let file = sealed(&seal, &plain).await;
            assert_eq!(file.len() as u64, seal.stored_size(size as u64));
            let mut read = Vec::new();
            age::Decryptor::new(&file[..])
                .unwrap()
                .decrypt(std::iter::once(&*identity))
                .unwrap()
                .read_to_end(&mut read)
                .unwrap();
            assert!(read == plain, "{size} bytes");
        }
    }
}

#[tokio::test]
#[allow(deprecated)]
async fn what_the_age_library_makes_opens_here() {
    let keys = Keyring::parse(TEST_KEY).unwrap();
    let recipient = TEST_KEY
        .parse::<age::x25519::Identity>()
        .unwrap()
        .to_public();
    for size in SIZES {
        let plain = content(size);
        let mut file = Vec::new();
        let mut writer = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
            .unwrap()
            .wrap_output(&mut file)
            .unwrap();
        writer.write_all(&plain).unwrap();
        writer.finish().unwrap();

        let header = file.len() - pieces::sealed_len(size as u64) as usize;
        let seal = keys.open(&file[..header]).unwrap();
        assert!(
            opened(&seal, &file, 0..size as u64, size as u64)
                .await
                .unwrap()
                == plain
        );
    }
}

#[tokio::test]
async fn any_stretch_can_be_read_alone() {
    let size = 3 * PIECE as u64 + 100;
    let piece = PIECE as u64;
    let plain = content(size as usize);
    let seal = Keyring::parse(TEST_KEY).unwrap().seal().unwrap();
    let file = sealed(&seal, &plain).await;
    for range in [
        0..1,
        0..size,
        piece - 1..piece + 1,
        piece..2 * piece,
        2 * piece + 5..size,
        size - 1..size,
        size..size,
    ] {
        let read = opened(&seal, &file, range.clone(), size).await.unwrap();
        assert!(
            read == plain[range.start as usize..range.end as usize],
            "{range:?}"
        );
    }
    // No more than the pieces that are needed.
    assert_eq!(
        Stretch::new(piece - 1..piece + 1, size).sealed(),
        0..2 * (piece + 16)
    );
    assert_eq!(
        Stretch::new(piece..piece + 1, size).sealed(),
        piece + 16..2 * (piece + 16)
    );
}

#[tokio::test]
async fn a_changed_file_does_not_open() {
    let size = 3 * PIECE as u64;
    let keys = Keyring::parse(TEST_KEY).unwrap();
    let seal = keys.seal().unwrap();
    let file = sealed(&seal, &content(size as usize)).await;
    let start = seal.header.len();
    let step = PIECE + 16;

    let mut changed = file.clone();
    changed[start + step + 5] ^= 1;
    // The pieces before the damage are fine and may be on their way already.
    assert!(opened(&seal, &changed, 0..size, size).await.is_err());
    assert!(opened(&seal, &changed, 0..5, size).await.is_ok());

    let mut swapped = file.clone();
    let (first, second) = swapped[start..].split_at_mut(step);
    first.swap_with_slice(&mut second[..step]);
    assert!(opened(&seal, &swapped, 0..5, size).await.is_err());

    // Cut off between two pieces, with a size to match: the last piece is not marked as such.
    let cut = &file[..start + 2 * step];
    let shorter = 2 * PIECE as u64;
    assert!(opened(&seal, cut, 0..shorter, shorter).await.is_err());
    assert!(opened(&seal, cut, 0..size, size).await.is_err());

    let mut header = seal.header.clone();
    header[40] ^= 1;
    assert!(keys.open(&header).is_err());
}

#[test]
fn sizes_go_both_ways() {
    for size in SIZES.map(|s| s as u64) {
        assert_eq!(pieces::plain_len(pieces::sealed_len(size)), Some(size));
    }
    // A lone tag after full pieces is no file.
    assert_eq!(pieces::plain_len(PIECE as u64 + 16 + 16), None);
    assert_eq!(pieces::plain_len(3), None);
}

#[test]
fn a_key_file_is_read_as_age_keygen_writes_it() {
    let other = new_key();
    let text = format!("# created: 2026-12-29\n# public key: age1...\n{other}\n\n  {TEST_KEY}  \n");
    let keys = Keyring::parse(&text).unwrap();
    let old = Keyring::parse(TEST_KEY).unwrap();
    assert!(keys.has(old.current()) && keys.current() != old.current());
    // Files made with the older key still open, but not the other way round.
    let seal = old.seal().unwrap();
    assert_eq!(keys.open(&seal.header).unwrap().key.0, seal.key.0);
    assert!(old.open(&keys.seal().unwrap().header).is_err());
}

#[test]
fn a_wrong_key_is_refused_without_repeating_it() {
    let half = &TEST_KEY[..40];
    let public = Keyring::parse(TEST_KEY).unwrap().current().to_string();
    for text in ["", "# only a comment", half, &public, "a password"] {
        let error = format!("{:#}", Keyring::parse(text).unwrap_err());
        assert!(text.is_empty() || !error.contains(text), "{error}");
    }
    let shown = format!("{:?}", Keyring::parse(TEST_KEY).unwrap());
    assert!(shown.contains(&public) && !shown.contains("SECRET"));
}

/// Two files never share a key, or two pieces with the same number would give each other away.
#[test]
fn every_file_has_its_own_key() {
    let keys = Keyring::parse(TEST_KEY).unwrap();
    let (a, b) = (keys.seal().unwrap(), keys.seal().unwrap());
    assert_ne!(a.key.0, b.key.0);
    assert_ne!(a.header, b.header);
}
/// The page encrypts the same content with the same key in src/upload/encrypt.test.ts, and must
/// come to the same bytes.
#[tokio::test]
async fn the_page_and_the_server_make_the_same_file() {
    let header = "YWdlLWVuY3J5cHRpb24ub3JnL3YxCi0+IFgyNTUxOSBvQ3M2bWxpY1NSVllUem56TnZTS1VJN3NJN1M3U21RMjRBdFlUQlFVMGpZCnNFRjRvOUNQZmV6cmtNZmNGVDE4aUtHUDJQQ203cTkxd1UzUVdlV0VJRGcKLT4gcEI0Si1ncmVhc2UgZEkKYjIxc0pyNlpVSjNXZCtuaFNjUQotLS0gTlhkL29iT0FmcFVyYWpFSnR6dmZHelFnM09jUE9uT3hHMGsyY1QyMmlLUQpQyWps5sOY4IdoXBU+UCv3";
    let header = STANDARD.decode(header).unwrap();
    let seal = Keyring::parse(TEST_KEY).unwrap().open(&header).unwrap();
    assert_eq!(
        STANDARD.encode(seal.key.0),
        "Z0HsYhEDV2ry9Z3v0DxGthBZcN00/sfcV/uE0hdSkJE="
    );
    let file = sealed(&seal, &content(2 * PIECE + 9)).await;
    assert_eq!(
        hex::encode(Sha256::digest(&file)),
        "b7b39630d0e64fbf6394b38e498a31213f6179410f712e0d41ee67448e30ace8"
    );
}
