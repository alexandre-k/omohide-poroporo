import { api } from '../api/client';
import { fromServer, isFromDrive } from '../direct/device';
import type { MomentItem } from '../types';

/** Above this a file is not read into the phone's memory. */
export const SHEET_LIMIT_BYTES = 50 * 1024 * 1024;
/** Other devices have more, or put it on their disk. */
export const SAVE_LIMIT_BYTES = 100 * 1024 * 1024;

/** An iPhone or iPad puts a download in the Files app. Only its share sheet reaches Photos. */
export function needsShareSheet(nav: Navigator = navigator): boolean {
  const apple =
    /iPhone|iPad|iPod/.test(nav.userAgent) ||
    // An iPad says that it is a Mac.
    (/Macintosh/.test(nav.userAgent) && nav.maxTouchPoints > 1);
  if (!apple || !nav.canShare) return false;
  return nav.canShare({ files: [new File([''], 'a.jpg', { type: 'image/jpeg' })] });
}

/** The browser takes it from here, so even a long video never sits in memory. */
export function download(moment: MomentItem): void {
  save(fromServer(api.originalUrl(moment.id)), '');
}

/** Puts a file that is already here where downloads go. */
export function keep(file: File): void {
  const url = URL.createObjectURL(file);
  save(url, file.name);
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function save(url: string, name: string): void {
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
}

/** Reads the original into memory. Null: too big for that. */
export async function readOriginal(
  moment: MomentItem,
  limit: number,
  signal: AbortSignal,
  onProgress: (fraction: number) => void,
): Promise<File | null> {
  const url = api.originalUrl(moment.id);
  try {
    return await read(url, moment, limit, signal, onProgress);
  } catch (err) {
    if (signal.aborted || !isFromDrive(url)) throw err;
    return read(fromServer(url), moment, limit, signal, onProgress);
  }
}

async function read(
  url: string,
  moment: MomentItem,
  limit: number,
  signal: AbortSignal,
  onProgress: (fraction: number) => void,
): Promise<File | null> {
  const res = await fetch(url, { credentials: 'include', signal });
  if (!res.ok || !res.body) throw new Error(`HTTP ${res.status}`);
  const size = Number(res.headers.get('Content-Length'));
  // Without a size there is no telling, so a video goes the safe way.
  if (size > limit || (!size && moment.type === 'video')) {
    await res.body.cancel();
    return null;
  }

  const chunks: BlobPart[] = [];
  let received = 0;
  const reader = res.body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    received += value.byteLength;
    if (size) onProgress(received / size);
  }
  if (size && received !== size) throw new Error('incomplete');

  const type = res.headers.get('Content-Type') ?? '';
  const name = /filename="([^"]+)"/.exec(res.headers.get('Content-Disposition') ?? '')?.[1];
  return new File(chunks, name ?? (moment.type === 'video' ? 'video.mp4' : 'photo.jpg'), { type });
}
