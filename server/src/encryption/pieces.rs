//! The content of an age file: pieces of 64 KiB, each encrypted with ChaCha20-Poly1305 under its
//! number and whether it is the last. A piece that was changed, moved, left out or cut off does
//! not open.

use std::{io, ops::Range};

use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt, stream};
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};

use super::{PayloadKey, Seal};

pub const PIECE: usize = 64 * 1024;
const TAG: usize = 16;
const SEALED_PIECE: usize = PIECE + TAG;

/// An empty file still has one, empty piece.
fn count(plain: u64) -> u64 {
    plain.div_ceil(PIECE as u64).max(1)
}

/// The size of all pieces together.
pub fn sealed_len(plain: u64) -> u64 {
    plain + count(plain) * TAG as u64
}

/// The size of the file in pieces of this size together. None: no file has such pieces.
pub fn plain_len(sealed: u64) -> Option<u64> {
    let plain = sealed.checked_sub(sealed.div_ceil(SEALED_PIECE as u64) * TAG as u64)?;
    (sealed_len(plain) == sealed).then_some(plain)
}

struct Cipher(LessSafeKey);

impl Cipher {
    fn new(key: &PayloadKey) -> Self {
        let key = UnboundKey::new(&CHACHA20_POLY1305, &key.0).expect("the key has 32 bytes");
        Self(LessSafeKey::new(key))
    }

    fn nonce(number: u64, last: bool) -> Nonce {
        let mut nonce = [0; 12];
        nonce[3..11].copy_from_slice(&number.to_be_bytes());
        nonce[11] = last.into();
        Nonce::assume_unique_for_key(nonce)
    }

    fn seal(&self, number: u64, last: bool, mut piece: BytesMut) -> Bytes {
        self.0
            .seal_in_place_append_tag(Self::nonce(number, last), Aad::empty(), &mut piece)
            .expect("a piece is never too long");
        piece.freeze()
    }

    fn open(&self, number: u64, last: bool, mut piece: BytesMut) -> io::Result<Bytes> {
        let plain = self
            .0
            .open_in_place(Self::nonce(number, last), Aad::empty(), &mut piece)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("encrypted piece {number} is damaged"),
                )
            })?
            .len();
        piece.truncate(plain);
        Ok(piece.freeze())
    }
}

/// The whole encrypted file, header included.
pub fn seal<S, E>(seal: &Seal, body: S) -> impl Stream<Item = Result<Bytes, E>> + Send + use<S, E>
where
    S: Stream<Item = Result<Bytes, E>> + Send + Unpin,
    E: Send,
{
    struct State<S> {
        body: S,
        cipher: Cipher,
        waiting: BytesMut,
        number: u64,
        ended: bool,
    }
    let state = State {
        body,
        cipher: Cipher::new(&seal.key),
        waiting: BytesMut::new(),
        number: 0,
        ended: false,
    };
    let header = Bytes::from(seal.header.clone());
    let pieces = stream::try_unfold(state, |mut s| async move {
        if s.ended {
            return Ok(None);
        }
        // A full piece may be the last one, which only the next byte or the end can tell.
        while s.waiting.len() <= PIECE && !s.ended {
            match s.body.next().await.transpose()? {
                Some(bytes) => s.waiting.extend_from_slice(&bytes),
                None => s.ended = true,
            }
        }
        let last = s.ended && s.waiting.len() <= PIECE;
        s.ended = last;
        let piece = s.waiting.split_to(s.waiting.len().min(PIECE));
        let sealed = s.cipher.seal(s.number, last, piece);
        s.number += 1;
        Ok(Some((sealed, s)))
    });
    stream::once(async { Ok(header) }).chain(pieces)
}

/// Where a stretch of a file is in its encrypted form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    plain: Range<u64>,
    size: u64,
}

impl Stretch {
    /// `plain` must lie within a file of `size` bytes.
    pub fn new(plain: Range<u64>, size: u64) -> Self {
        debug_assert!(plain.start <= plain.end && plain.end <= size);
        Self { plain, size }
    }

    fn first(&self) -> u64 {
        // The end of a full file is still in its last piece.
        (self.plain.start / PIECE as u64).min(count(self.size) - 1)
    }

    /// The bytes to read, counted from the first piece. Whole pieces, because half a piece does
    /// not open.
    pub fn sealed(&self) -> Range<u64> {
        let start = self.first() * SEALED_PIECE as u64;
        let pieces = count(self.plain.end).max(self.first() + 1);
        start..(pieces * SEALED_PIECE as u64).min(sealed_len(self.size))
    }

    /// Opens what was read for `sealed`. Fails when it ends early.
    pub fn open<S, E>(
        self,
        key: &PayloadKey,
        body: S,
    ) -> impl Stream<Item = io::Result<Bytes>> + Send + use<S, E>
    where
        S: Stream<Item = Result<Bytes, E>> + Send + Unpin,
        E: Into<Box<dyn std::error::Error + Send + Sync>> + Send,
    {
        struct State<S> {
            body: S,
            cipher: Cipher,
            waiting: BytesMut,
            number: u64,
            left: u64,
            want: Stretch,
        }
        let sealed = self.sealed();
        let state = State {
            body,
            cipher: Cipher::new(key),
            waiting: BytesMut::new(),
            number: self.first(),
            left: sealed.end - sealed.start,
            want: self,
        };
        stream::try_unfold(state, |mut s| async move {
            if s.left == 0 {
                return Ok(None);
            }
            let length = s.left.min(SEALED_PIECE as u64) as usize;
            while s.waiting.len() < length {
                match s.body.next().await.transpose().map_err(io::Error::other)? {
                    Some(bytes) => s.waiting.extend_from_slice(&bytes),
                    None => {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "an encrypted file ended early",
                        ));
                    }
                }
            }
            let last = s.number == count(s.want.size) - 1;
            let piece = s.waiting.split_to(length);
            let plain = s.cipher.open(s.number, last, piece)?;
            let at = s.number * PIECE as u64;
            let from = s
                .want
                .plain
                .start
                .saturating_sub(at)
                .min(plain.len() as u64);
            let to = s.want.plain.end.saturating_sub(at).min(plain.len() as u64);
            s.number += 1;
            s.left -= length as u64;
            Ok(Some((plain.slice(from as usize..to.max(from) as usize), s)))
        })
    }
}
