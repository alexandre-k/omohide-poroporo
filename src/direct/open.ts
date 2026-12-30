import { chacha20poly1305 } from '@noble/ciphers/chacha.js';

/**
 * Opens an encrypted file that comes straight from Google Drive, the reverse of
 * src/upload/encrypt.ts. Every piece is checked before anything of it is shown: that it is whole,
 * that it stands at its place in this file, and that the file ends where it should.
 */

/** From the server (`DirectFile` in server/src/storage/mod.rs). */
export interface DirectFile {
  /** Good for nothing without the token. */
  url: string;
  token: string;
  /** In seconds. */
  expires_in: number;
  /** Where the first piece begins, behind the header. */
  start: number;
  /** For this one file. In Base64. */
  key: string;
  /** Of the photo or video itself. */
  size: number;
  mime_type: string;
}

const PIECE = 64 * 1024;
const TAG = 16;
const SEALED_PIECE = PIECE + TAG;
/** Asked from Drive at first, so that something shows soon, and later, so that it is not asked often. */
export const FIRST_WINDOW = 4;
export const LARGEST_WINDOW = 128;

/** Some pieces of a file, one after another. */
export interface Window {
  first: number;
  /** One more than the last. */
  end: number;
  /** Where they are in the encrypted file. Both ends belong to it, as in a `Range` header. */
  range: string;
  bytes: number;
}

const piecesOf = (file: DirectFile) => Math.ceil(file.size / PIECE);

/** At most `most` pieces from the byte at `at` of the photo or video on, and none after `last`. */
export function windowAt(file: DirectFile, at: number, last: number, most: number): Window {
  const first = Math.floor(at / PIECE);
  const end = Math.min(first + most, Math.floor(last / PIECE) + 1);
  const from = file.start + first * SEALED_PIECE;
  const to = Math.min(file.start + end * SEALED_PIECE, file.start + file.size + piecesOf(file) * TAG);
  return { first, end, range: `bytes=${from}-${to - 1}`, bytes: to - from };
}

/** What is in the window. `offset` is where that begins in the photo or video. */
export function openWindow(
  file: DirectFile,
  { first, end, bytes }: Window,
  sealed: Uint8Array,
): { offset: number; content: Uint8Array<ArrayBuffer> } {
  if (sealed.length !== bytes) throw new Error('incomplete');
  const key = Uint8Array.from(atob(file.key), (c) => c.charCodeAt(0));
  const pieces = piecesOf(file);
  const content = new Uint8Array(bytes - (end - first) * TAG);
  const nonce = new Uint8Array(12);
  const view = new DataView(nonce.buffer);
  for (let number = first; number < end; number++) {
    view.setUint32(7, number);
    nonce[11] = number === pieces - 1 ? 1 : 0;
    const at = (number - first) * SEALED_PIECE;
    // Throws when the piece is not exactly what the album put there.
    const plain = chacha20poly1305(key, nonce).decrypt(sealed.subarray(at, at + SEALED_PIECE));
    content.set(plain, (number - first) * PIECE);
  }
  return { offset: first * PIECE, content };
}
