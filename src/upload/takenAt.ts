/** When a photo or video was taken, read from the file itself. */

export interface TakenAt {
  /** Unix time in seconds. */
  at: number;
  /** camera: written by the camera. file: only the date of the file, which can be a later copy. */
  source: 'camera' | 'file';
}

/** Cameras often leave out the time zone. The family lives in Japan. */
const DEFAULT_OFFSET = '+09:00';
/** JPEG and most others keep their metadata at the start; HEIC may keep it anywhere. */
const HEAD_BYTES = 256 * 1024;
const MAX_WHOLE_FILE = 40 * 1024 * 1024;
const MAX_MOVIE_HEADER = 20 * 1024 * 1024;
/** MP4 and MOV count from 1904. */
const SECONDS_1904_TO_1970 = 2_082_844_800;
const EARLIEST = Date.UTC(1990, 0, 1) / 1000;

export async function readTakenAt(file: File, now = Date.now() / 1000): Promise<TakenAt> {
  const plausible = (at: number | undefined): at is number =>
    at !== undefined && at >= EARLIEST && at <= now + 24 * 3600;
  try {
    const at = file.type.startsWith('video/') ? await videoDate(file) : await photoDate(file);
    if (plausible(at)) return { at, source: 'camera' };
  } catch {
    // A damaged or unknown file has no date of its own.
  }
  const modified = Math.floor(file.lastModified / 1000);
  return { at: plausible(modified) ? modified : Math.floor(now), source: 'file' };
}

async function photoDate(file: File): Promise<number | undefined> {
  const isHeic = /hei[cf]$/i.test(file.type) || /\.hei[cf]$/i.test(file.name);
  const size = isHeic && file.size <= MAX_WHOLE_FILE ? file.size : HEAD_BYTES;
  const bytes = new Uint8Array(await file.slice(0, size).arrayBuffer());
  const tiff = findExif(bytes);
  return tiff === undefined ? undefined : exifDate(bytes.subarray(tiff));
}

/** Where the EXIF block starts: "II*\0" or "MM\0*" right after the name of the block. */
function findExif(bytes: Uint8Array): number | undefined {
  const named = (end: number, name: string) =>
    end >= name.length &&
    [...name].every((char, i) => bytes[end - name.length + i] === char.charCodeAt(0));
  for (let i = 4; i + 8 < bytes.length; i++) {
    const little = bytes[i] === 0x49 && bytes[i + 1] === 0x49 && bytes[i + 2] === 0x2a;
    const big = bytes[i] === 0x4d && bytes[i + 1] === 0x4d && bytes[i + 3] === 0x2a;
    if (!little && !big) continue;
    // JPEG and HEIC, PNG, WebP (with the length in between).
    if (named(i, 'Exif\0\0') || named(i, 'eXIf') || named(i - 4, 'EXIF')) return i;
  }
  return undefined;
}

function exifDate(tiff: Uint8Array): number | undefined {
  const view = new DataView(tiff.buffer, tiff.byteOffset, tiff.byteLength);
  const little = tiff[0] === 0x49;
  const read = (directory: number, tag: number): { value: number; text: string } | undefined => {
    const count = view.getUint16(directory, little);
    for (let i = 0; i < count; i++) {
      const entry = directory + 2 + i * 12;
      if (view.getUint16(entry, little) !== tag) continue;
      const length = view.getUint32(entry + 4, little);
      const value = view.getUint32(entry + 8, little);
      const from = length > 4 ? value : entry + 8;
      const text = String.fromCharCode(...tiff.subarray(from, from + Math.min(length, 32)));
      return { value, text: text.replace(/\0.*$/s, '') };
    }
    return undefined;
  };

  const details = read(view.getUint32(4, little), 0x8769)?.value;
  if (details === undefined) return undefined;
  // DateTimeOriginal, or DateTimeDigitized, each with its own time zone.
  for (const [date, zone] of [
    [0x9003, 0x9011],
    [0x9004, 0x9012],
  ]) {
    const parts = read(details, date)?.text.match(
      /^(\d{4}):(\d\d):(\d\d) (\d\d):(\d\d):(\d\d)/,
    );
    if (!parts) continue;
    const [, y, mo, d, h, mi, s] = parts;
    const offset = read(details, zone)?.text.match(/^[+-]\d\d:\d\d/)?.[0] ?? DEFAULT_OFFSET;
    const at = Date.parse(`${y}-${mo}-${d}T${h}:${mi}:${s}${offset}`) / 1000;
    if (Number.isFinite(at)) return at;
  }
  return undefined;
}

async function videoDate(file: File): Promise<number | undefined> {
  const header = await movieHeader(file);
  if (!header) return undefined;
  // iPhones write the local time in words. The number below can be when the video was converted.
  const text = new TextDecoder('latin1').decode(header);
  const written = text.match(
    /(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.\d+)?(Z|[+-]\d\d:?\d\d)/,
  );
  if (written) {
    const zone = written[2].replace(/^([+-]\d\d)(\d\d)$/, '$1:$2');
    const at = Date.parse(written[1] + zone) / 1000;
    if (Number.isFinite(at)) return at;
  }
  const mvhd = text.indexOf('mvhd');
  if (mvhd < 0) return undefined;
  const view = new DataView(header.buffer, header.byteOffset + mvhd + 4);
  const long = view.getUint8(0) === 1;
  const since1904 = long ? Number(view.getBigUint64(4)) : view.getUint32(4);
  return since1904 - SECONDS_1904_TO_1970;
}

/** The "moov" box, wherever it is, without reading the pictures and sound around it. */
async function movieHeader(file: File): Promise<Uint8Array | undefined> {
  for (let at = 0; at + 8 <= file.size; ) {
    const view = new DataView(await file.slice(at, at + 16).arrayBuffer());
    let size = view.getUint32(0);
    if (size === 1 && view.byteLength === 16) size = Number(view.getBigUint64(8));
    if (size === 0) size = file.size - at;
    if (size < 8) return undefined;
    const isMoov = view.getUint32(4) === 0x6d6f6f76;
    if (isMoov) {
      if (size > MAX_MOVIE_HEADER) return undefined;
      return new Uint8Array(await file.slice(at, at + size).arrayBuffer());
    }
    at += size;
  }
  return undefined;
}
