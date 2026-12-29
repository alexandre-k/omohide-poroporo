/**
 * The MD5 of a file, as Google Drive gives it for a stored one. The browser's own crypto has no
 * MD5 and wants the whole file in memory, which a phone does not have for a long video.
 */

const CHUNK_BYTES = 4 * 1024 * 1024;

const SHIFTS = [
  [7, 12, 17, 22],
  [5, 9, 14, 20],
  [4, 11, 16, 23],
  [6, 10, 15, 21],
];
const SINES = Int32Array.from({ length: 64 }, (_, i) =>
  Math.floor(Math.abs(Math.sin(i + 1)) * 2 ** 32),
);
const ROTATIONS = Int32Array.from({ length: 64 }, (_, i) => SHIFTS[i >> 4][i & 3]);
const WORDS = Int32Array.from({ length: 64 }, (_, i) =>
  [i, 5 * i + 1, 3 * i + 5, 7 * i][i >> 4] & 15,
);

function addBlocks(state: Int32Array, bytes: Uint8Array): void {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const words = new Int32Array(16);
  for (let at = 0; at < bytes.length; at += 64) {
    for (let i = 0; i < 16; i++) words[i] = view.getInt32(at + i * 4, true);
    let a = state[0];
    let b = state[1];
    let c = state[2];
    let d = state[3];
    for (let i = 0; i < 64; i++) {
      let mix: number;
      if (i < 16) mix = (b & c) | (~b & d);
      else if (i < 32) mix = (d & b) | (~d & c);
      else if (i < 48) mix = b ^ c ^ d;
      else mix = c ^ (b | ~d);
      const sum = (a + mix + SINES[i] + words[WORDS[i]]) | 0;
      a = d;
      d = c;
      c = b;
      b = (b + ((sum << ROTATIONS[i]) | (sum >>> (32 - ROTATIONS[i])))) | 0;
    }
    state[0] += a;
    state[1] += b;
    state[2] += c;
    state[3] += d;
  }
}

export async function md5(file: Blob, signal?: AbortSignal): Promise<string> {
  const state = Int32Array.of(0x67452301, 0xefcdab89 | 0, 0x98badcfe | 0, 0x10325476);
  const whole = file.size - (file.size % 64);
  for (let at = 0; at < whole; at += CHUNK_BYTES) {
    signal?.throwIfAborted();
    const end = Math.min(at + CHUNK_BYTES, whole);
    addBlocks(state, new Uint8Array(await file.slice(at, end).arrayBuffer()));
  }

  const rest = new Uint8Array(await file.slice(whole).arrayBuffer());
  const last = new Uint8Array(rest.length < 56 ? 64 : 128);
  last.set(rest);
  last[rest.length] = 0x80;
  const bits = BigInt(file.size) * 8n;
  new DataView(last.buffer).setBigUint64(last.length - 8, bits, true);
  addBlocks(state, last);

  const out = new DataView(new ArrayBuffer(16));
  state.forEach((word, i) => out.setInt32(i * 4, word, true));
  return Array.from({ length: 16 }, (_, i) =>
    out.getUint8(i).toString(16).padStart(2, '0'),
  ).join('');
}
