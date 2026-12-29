import type { MomentItem } from '../types';
import { cropToFill, type Pictures, type Size } from './layout';
import type { JpegPicture } from './pdf';

/** Sharp at 300 dots per inch across a whole A4 page. More would only make the file bigger. */
const LONG_SIDE = 2200;
const PRINT_DPI = 300;
const PHOTO_TIMEOUT_MS = 60_000;
const VIDEO_OPEN_TIMEOUT_MS = 45_000;
const VIDEO_SEEK_TIMEOUT_MS = 20_000;

export interface LoadedPictures extends Pictures {
  canvases: HTMLCanvasElement[];
  /** Only the small preview could be read, not the original. */
  fromPreview: boolean;
}

/** The pictures for one moment. `pick` is the second of the video the person chose. */
export async function loadPictures(
  moment: MomentItem,
  pick: number | undefined,
  signal: AbortSignal,
): Promise<LoadedPictures> {
  try {
    if (moment.type === 'video') return await loadStills(moment.mediaUrl, pick, signal);
    const canvas = await loadPhoto(moment.mediaUrl, signal);
    return onePicture(canvas, false, false);
  } catch {
    signal.throwIfAborted();
    // A format this browser cannot show, or no answer. The preview still tells the story.
    const canvas = await loadPhoto(moment.imageUrl, signal);
    return onePicture(canvas, moment.type === 'video', true);
  }
}

/** Phones keep the memory of a canvas for a while unless it is emptied. */
export function releasePictures({ canvases }: LoadedPictures) {
  for (const canvas of canvases) canvas.width = canvas.height = 0;
}

/** Cuts the picture to the shape of `box` (millimetres), at the size it is printed. */
export async function encodePicture(source: HTMLCanvasElement, box: Size): Promise<JpegPicture> {
  const crop = cropToFill({ w: source.width, h: source.height }, box);
  const scale = Math.min(1, ((box.w / 25.4) * PRINT_DPI) / crop.w);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(crop.w * scale));
  canvas.height = Math.max(1, Math.round(crop.h * scale));
  const ctx = context(canvas);
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(source, crop.x, crop.y, crop.w, crop.h, 0, 0, canvas.width, canvas.height);
  return toJpeg(canvas);
}

/** A letter the book's font does not have, drawn with the fonts of this device. */
export async function drawLetter(text: string, color: string): Promise<JpegPicture> {
  const px = 200;
  const canvas = document.createElement('canvas');
  canvas.width = px;
  canvas.height = px;
  const ctx = context(canvas);
  ctx.fillStyle = '#fff';
  ctx.fillRect(0, 0, px, px);
  ctx.fillStyle = color;
  ctx.font = `${px * 0.86}px "Noto Sans JP", sans-serif`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(text, px / 2, px * 0.54, px);
  return toJpeg(canvas);
}

function context(canvas: HTMLCanvasElement): CanvasRenderingContext2D {
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('no canvas');
  return ctx;
}

async function toJpeg(canvas: HTMLCanvasElement): Promise<JpegPicture> {
  const { width, height } = canvas;
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, 'image/jpeg', 0.88),
  );
  canvas.width = canvas.height = 0;
  if (!blob || blob.type !== 'image/jpeg') throw new Error('no picture');
  return { blob, width, height };
}

function onePicture(
  canvas: HTMLCanvasElement,
  isVideo: boolean,
  fromPreview: boolean,
): LoadedPictures {
  return {
    canvases: [canvas],
    size: { w: canvas.width, h: canvas.height },
    count: 1,
    main: 0,
    isVideo,
    fromPreview,
  };
}

/** The album's files come from this site. When the API lives on another one, its permission has to
 * be asked for, or the browser refuses to hand the picture on. */
function allowReading(element: HTMLImageElement | HTMLVideoElement, url: string) {
  if (new URL(url, location.href).origin !== location.origin) {
    element.crossOrigin = 'use-credentials';
  }
}

async function loadPhoto(url: string, signal: AbortSignal): Promise<HTMLCanvasElement> {
  const image = new Image();
  allowReading(image, url);
  try {
    await inTime(PHOTO_TIMEOUT_MS, signal, (resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error('unreadable picture'));
      image.src = url;
    });
    return copy(image, image.naturalWidth, image.naturalHeight);
  } finally {
    image.onload = image.onerror = null;
    image.src = '';
  }
}

function copy(source: CanvasImageSource, width: number, height: number): HTMLCanvasElement {
  if (!width || !height) throw new Error('empty picture');
  const scale = Math.min(1, LONG_SIDE / Math.max(width, height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(height * scale);
  const ctx = context(canvas);
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height);
  return canvas;
}

/** Where to look in a video: away from the shaky first and last moments. */
export function stillTimes(duration: number, pick?: number): number[] {
  if (!Number.isFinite(duration) || duration <= 0) return [pick ?? 0];
  const spread = [0.12, 0.5, 0.85].map((part) => part * duration);
  if (pick === undefined) return spread;
  const nearest = spread.reduce((a, b) => (Math.abs(b - pick) < Math.abs(a - pick) ? b : a));
  return [...spread.filter((t) => t !== nearest), Math.min(pick, duration)].sort((a, b) => a - b);
}

async function loadStills(
  url: string,
  pick: number | undefined,
  signal: AbortSignal,
): Promise<LoadedPictures> {
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.preload = 'auto';
  allowReading(video, url);
  const canvases: HTMLCanvasElement[] = [];
  try {
    await inTime(VIDEO_OPEN_TIMEOUT_MS, signal, (resolve, reject) => {
      video.addEventListener('error', () => reject(new Error('unreadable video')));
      video.addEventListener('loadedmetadata', () => {
        // Safari on iPhones loads no picture of a video that never played.
        void video
          .play()
          ?.catch(() => undefined)
          .then(() => {
            video.pause();
            resolve();
          });
      });
      video.src = url;
    });

    const times = stillTimes(video.duration, pick);
    const taken: number[] = [];
    for (const time of times) {
      try {
        await seek(video, time, signal);
        canvases.push(copy(video, video.videoWidth, video.videoHeight));
        taken.push(time);
      } catch (error) {
        signal.throwIfAborted();
        // One still is enough for the book.
        if (time === times.at(-1) && canvases.length === 0) throw error;
      }
    }
    const chosen = pick === undefined ? -1 : taken.indexOf(Math.min(pick, video.duration || pick));
    return {
      canvases,
      size: { w: canvases[0].width, h: canvases[0].height },
      count: canvases.length,
      main: chosen >= 0 ? chosen : clearest(canvases.map(scoreOf)),
      isVideo: true,
      fromPreview: false,
    };
  } finally {
    // Phones can only have a few videos open at a time.
    video.pause();
    video.removeAttribute('src');
    video.load();
  }
}

async function seek(video: HTMLVideoElement, time: number, signal: AbortSignal) {
  await inTime(VIDEO_SEEK_TIMEOUT_MS, signal, (resolve, reject) => {
    const done = () => {
      if (video.seeking || video.readyState < 2) return;
      for (const event of ['seeked', 'canplay']) video.removeEventListener(event, done);
      resolve();
    };
    for (const event of ['seeked', 'canplay']) video.addEventListener(event, done);
    video.addEventListener('error', () => reject(new Error('unreadable video')), { once: true });
    video.currentTime = time;
  });
  // The picture can arrive a moment after the event that announces it.
  await new Promise<void>((resolve) => {
    setTimeout(resolve, 200);
    video.requestVideoFrameCallback?.(() => resolve());
  });
}

function inTime(
  ms: number,
  signal: AbortSignal,
  start: (resolve: () => void, reject: (error: unknown) => void) => void,
): Promise<void> {
  signal.throwIfAborted();
  return new Promise<void>((resolve, reject) => {
    const stop = () => reject(signal.reason);
    const timer = setTimeout(() => reject(new Error('timed out')), ms);
    const end = <T extends unknown[]>(then: (...args: T) => void) => (...args: T) => {
      clearTimeout(timer);
      signal.removeEventListener('abort', stop);
      then(...args);
    };
    signal.addEventListener('abort', stop);
    start(end(resolve), end(reject));
  });
}

/** How much detail a still shows, and whether it is too dark or too bright to print well. */
function scoreOf(canvas: HTMLCanvasElement): number {
  const w = 96;
  const h = Math.max(2, Math.round((96 * canvas.height) / canvas.width));
  const small = document.createElement('canvas');
  small.width = w;
  small.height = h;
  const ctx = context(small);
  ctx.drawImage(canvas, 0, 0, w, h);
  const score = sharpness(ctx.getImageData(0, 0, w, h).data, w, h);
  small.width = small.height = 0;
  return score;
}

export function sharpness(rgba: ArrayLike<number>, w: number, h: number): number {
  const light = (x: number, y: number) => {
    const at = 4 * (y * w + x);
    return 0.3 * rgba[at] + 0.6 * rgba[at + 1] + 0.1 * rgba[at + 2];
  };
  let edges = 0;
  let sum = 0;
  for (let y = 1; y < h; y++) {
    for (let x = 1; x < w; x++) {
      edges += Math.abs(light(x, y) - light(x - 1, y)) + Math.abs(light(x, y) - light(x, y - 1));
      sum += light(x, y);
    }
  }
  const pixels = (w - 1) * (h - 1);
  const mean = sum / pixels;
  const exposure = mean < 40 ? mean / 40 : mean > 215 ? Math.max(0, 255 - mean) / 40 : 1;
  return (edges / pixels) * exposure;
}

/** The middle still, unless another one is clearly sharper. */
export function clearest(scores: number[]): number {
  const middle = Math.floor(scores.length / 2);
  const best = scores.indexOf(Math.max(...scores));
  return scores[best] > scores[middle] * 1.15 ? best : middle;
}
