import { chacha20poly1305 } from '@noble/ciphers/chacha.js';

/**
 * Encrypts a file while it is sent, so that Google never has it any other way. The result is a
 * file of the `age` tool: a header, which the server made, and the content in pieces of 64 KiB
 * (server/src/encryption/pieces.rs opens them). The key is for this one file. The same file with
 * the same key gives the same bytes, so a broken upload goes on in the middle.
 */

/** From the server, in Base64. */
export interface FileKey {
  header: string;
  key: string;
}

const PIECE = 64 * 1024;
const TAG = 16;
const SEALED_PIECE = PIECE + TAG;
/** Read at once: far fewer waits than piece by piece, and still a short stop for the screen. */
const READ = 16;
/** Drive takes a file in parts that end at a multiple of this. */
const DRIVE_STEP = 256 * 1024;
/** Sent with one request. As much is in memory, encrypted, for each file on its way. */
export const PART_BYTES = 32 * 1024 * 1024;

const bytesOf = (base64: string) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));

export class EncryptedFile {
  readonly size: number;
  private readonly header: Uint8Array;
  private readonly key: Uint8Array;
  /** An empty file still has one, empty piece. */
  private readonly pieces: number;

  constructor(
    private readonly file: Blob,
    { header, key }: FileKey,
  ) {
    this.header = bytesOf(header);
    this.key = bytesOf(key);
    this.pieces = Math.max(1, Math.ceil(file.size / PIECE));
    this.size = this.header.length + file.size + this.pieces * TAG;
  }

  /** What goes with the next request: the bytes of the encrypted file from `from` on. */
  async part(from: number): Promise<Blob> {
    const end = Math.floor((from + PART_BYTES) / DRIVE_STEP) * DRIVE_STEP;
    return new Blob([await this.bytes(from, Math.min(end, this.size))]);
  }

  async bytes(from: number, to: number): Promise<Uint8Array<ArrayBuffer>> {
    const out = new Uint8Array(to - from);
    /** Puts down what of `bytes`, which belongs at `at` in the encrypted file, was asked for. */
    const put = (bytes: Uint8Array, at: number) => {
      const wanted = bytes.subarray(Math.max(0, from - at), Math.max(0, to - at));
      if (wanted.length > 0) out.set(wanted, Math.max(0, at - from));
    };
    put(this.header, 0);

    const start = this.header.length;
    const first = Math.max(0, Math.floor((from - start) / SEALED_PIECE));
    const last = Math.min(this.pieces, Math.ceil((to - start) / SEALED_PIECE));
    for (let i = first; i < last; i += READ) {
      const count = Math.min(READ, last - i);
      const plain = await this.read(i * PIECE, (i + count) * PIECE);
      for (let j = 0; j < count; j++) {
        const piece = plain.subarray(j * PIECE, (j + 1) * PIECE);
        put(this.seal(i + j, piece), start + (i + j) * SEALED_PIECE);
      }
    }
    return out;
  }

  private async read(from: number, to: number): Promise<Uint8Array> {
    try {
      return new Uint8Array(await this.file.slice(from, to).arrayBuffer());
    } catch {
      throw new Error('ファイルを読み込めませんでした。もう一度選んでください。');
    }
  }

  /** Under its number and whether it is the last, so that none can be moved or left out. */
  private seal(number: number, piece: Uint8Array): Uint8Array {
    const nonce = new Uint8Array(12);
    new DataView(nonce.buffer).setUint32(7, number);
    nonce[11] = number === this.pieces - 1 ? 1 : 0;
    return chacha20poly1305(this.key, nonce).encrypt(piece);
  }
}
