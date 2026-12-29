import { api } from '../api/client';
import type { MomentItem } from '../types';
import type { MomentQuery } from '../utils/momentPages';
import { parseFont, type BookFont } from './font';
import fontUrl from './font/ZenMaruGothic-Medium.ttf?url';
import type { BookTools } from './makeBook';
import {
  drawLetter,
  encodePicture,
  loadPictures,
  releasePictures,
  type LoadedPictures,
} from './stills';

/** Everything in the album, newest first. */
export async function loadAlbum(signal: AbortSignal): Promise<MomentItem[]> {
  const found = new Map<string, MomentItem>();
  const everything: MomentQuery = { people: [], order: 'captured' };
  let cursor: string | null = null;
  do {
    const page = await api.getMomentPage(everything, cursor, 'older', 100);
    signal.throwIfAborted();
    for (const moment of page.moments) found.set(moment.id, moment);
    cursor = page.nextCursor;
  } while (cursor);
  return [...found.values()];
}

async function loadFont(signal: AbortSignal): Promise<BookFont> {
  const res = await fetch(fontUrl, { signal });
  if (!res.ok) throw new Error(`font: HTTP ${res.status}`);
  return parseFont(new Uint8Array(await res.arrayBuffer()));
}

export async function browserTools(signal: AbortSignal): Promise<BookTools<LoadedPictures>> {
  return {
    font: await loadFont(signal),
    load: loadPictures,
    encode: (pictures, index, box) => encodePicture(pictures.canvases[index], box),
    release: releasePictures,
    drawLetter,
  };
}

/** Phones switch their screen off after a while, and the browser stops working with it. */
export async function keepScreenOn(): Promise<() => void> {
  try {
    const lock = await navigator.wakeLock.request('screen');
    return () => void lock.release().catch(() => undefined);
  } catch {
    return () => undefined;
  }
}
