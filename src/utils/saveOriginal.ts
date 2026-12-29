import { api } from '../api/client';
import type { MomentItem } from '../types';

/** Above this a file is not read into the phone's memory. */
export const SHEET_LIMIT_BYTES = 50 * 1024 * 1024;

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
  const link = document.createElement('a');
  link.href = api.originalUrl(moment.id);
  link.download = '';
  link.click();
}

/** Reads the original for the share sheet. Null: too big for that. */
export async function readForShareSheet(
  moment: MomentItem,
  signal: AbortSignal,
  onProgress: (fraction: number) => void,
): Promise<File | null> {
  const res = await fetch(api.originalUrl(moment.id), { credentials: 'include', signal });
  if (!res.ok || !res.body) throw new Error(`HTTP ${res.status}`);
  const size = Number(res.headers.get('Content-Length'));
  // Without a size there is no telling, so a video goes the safe way.
  if (size > SHEET_LIMIT_BYTES || (!size && moment.type === 'video')) {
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
