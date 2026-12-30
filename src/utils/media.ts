import { COPY_EDGE } from './screenSize';

export interface PreparedThumbnail {
  blob: Blob | null;
  durationSec?: number;
}

const MAX_THUMB_DIM = 640;
/** Below this the original is not much larger than a copy would be. */
const COPY_FROM_DIM = 2560;
/** After this long the file goes without a preview picture. */
const PHOTO_TIMEOUT_MS = 15_000;
const VIDEO_TIMEOUT_MS = 10_000;
/** After a video without a picture, the next ones get less: with many the waits would add up. */
const NEXT_VIDEO_TIMEOUT_MS = 2_500;
/** A video that comes from the album first has to load. */
const ALBUM_VIDEO_TIMEOUT_MS = 45_000;

let lastVideoFailed = false;

let thumbMime: string | undefined;

/** WebP, or JPEG in browsers that cannot write WebP (Safari would silently write a big PNG). */
export function thumbnailMimeType(): string {
  if (!thumbMime) {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    thumbMime = canvas.toDataURL('image/webp').startsWith('data:image/webp')
      ? 'image/webp'
      : 'image/jpeg';
  }
  return thumbMime;
}

/** The album's files come from this site. When the API lives on another one, its permission has to
 * be asked for, or the browser refuses to hand the picture on. */
export function allowReading(element: HTMLImageElement | HTMLVideoElement, url: string) {
  if (new URL(url, location.href).origin !== location.origin) {
    element.crossOrigin = 'use-credentials';
  }
}

/** Enough to tell a dark evening from nothing at all. */
const BLANK_BELOW = 16;

/**
 * Black all over. A video that opens with black has such frames, and a phone that is not done
 * with a frame draws nothing, which a JPEG keeps as black.
 */
export function isBlank(source: HTMLImageElement | HTMLVideoElement): boolean {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return false;
  ctx.drawImage(source, 0, 0, 16, 16);
  const { data } = ctx.getImageData(0, 0, 16, 16);
  // Red, green, blue and how solid it is. What was never drawn is 0 everywhere.
  return data.every((value, i) => i % 4 === 3 || value < BLANK_BELOW);
}

/** The frame a video shows right now, as a preview. Null: nothing to see in it. */
export async function drawFrame(video: HTMLVideoElement): Promise<Blob | null> {
  if (video.readyState < 2 || !video.videoWidth || isBlank(video)) return null;
  return drawThumbnail(video, video.videoWidth, video.videoHeight);
}

/** Reads the picture before it returns, so the element can show something else right after. */
async function drawThumbnail(
  source: HTMLImageElement | HTMLVideoElement,
  width: number,
  height: number,
  longest = MAX_THUMB_DIM,
): Promise<Blob | null> {
  const scale = Math.min(1, longest / Math.max(width, height, 1));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve) => {
    canvas.toBlob(
      (blob) => {
        // iOS keeps the memory of a canvas for a while unless it is emptied.
        canvas.width = canvas.height = 0;
        resolve(blob);
      },
      thumbnailMimeType(),
      0.8,
    );
  });
}

async function loadImage(url: string): Promise<HTMLImageElement> {
  const img = new Image();
  await new Promise((resolve, reject) => {
    img.onload = resolve;
    img.onerror = reject;
    img.src = url;
  });
  return img;
}

async function photoThumbnail(url: string): Promise<PreparedThumbnail> {
  const img = await loadImage(url);
  return { blob: await drawThumbnail(img, img.width, img.height) };
}

/** A photo in the size of a screen. Null when that is hardly smaller, or shows nothing. */
export async function drawScreenCopy(photo: HTMLImageElement): Promise<Blob | null> {
  const { naturalWidth: width, naturalHeight: height } = photo;
  if (Math.max(width, height) <= COPY_FROM_DIM || isBlank(photo)) return null;
  return drawThumbnail(photo, width, height, COPY_EDGE);
}

export async function screenCopyOf(file: File): Promise<Blob | null> {
  const url = URL.createObjectURL(file);
  try {
    return await drawScreenCopy(await loadImage(url));
  } finally {
    URL.revokeObjectURL(url);
  }
}

function videoThumbnail(
  url: string,
  onDuration: (seconds: number) => void,
  signal: AbortSignal,
): Promise<PreparedThumbnail> {
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.preload = 'auto';
  // A picked file is on this device.
  if (!url.startsWith('blob:')) allowReading(video, url);

  return new Promise<PreparedThumbnail>((resolve, reject) => {
    let drawing = false;
    let seekTo = 0;

    // Safari on iOS stops after the metadata of a video that never played: no `loadeddata`, no
    // picture. So the seek starts at `loadedmetadata`, a muted play() makes it load a frame, and
    // the first event with a frame at the right place wins.
    const draw = () => {
      if (drawing || video.readyState < 2 || video.currentTime < seekTo - 0.1) return;
      try {
        // It plays on, and the next event brings a later frame.
        if (isBlank(video)) return;
      } catch (err) {
        reject(err);
        return;
      }
      drawing = true;
      video.pause();
      drawThumbnail(video, video.videoWidth, video.videoHeight).then(
        (blob) => resolve({ blob }),
        reject,
      );
    };
    for (const event of ['loadeddata', 'seeked', 'canplay', 'timeupdate']) {
      video.addEventListener(event, draw);
    }
    video.addEventListener('loadedmetadata', () => {
      if (Number.isFinite(video.duration)) {
        onDuration(Math.max(1, Math.round(video.duration)));
        seekTo = Math.min(0.5, video.duration / 2);
      }
      video.currentTime = seekTo;
      video.play()?.catch(() => undefined);
    });
    video.addEventListener('ended', () => {
      if (!drawing) reject(new Error('nothing but black'));
    });
    video.addEventListener('error', () => reject(new Error('unreadable video')));
    signal.addEventListener('abort', () => reject(new Error('timed out')));
    video.src = url;
  }).finally(() => {
    // Phones can only have a few videos open at a time.
    video.pause();
    video.removeAttribute('src');
    video.load();
  });
}

/** Never fails and never takes long: a file without a preview can still be posted. */
export async function createMediaThumbnail(file: File): Promise<PreparedThumbnail> {
  const isVideo = file.type.startsWith('video/');
  const url = URL.createObjectURL(file);
  const timeout = new AbortController();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let durationSec: number | undefined;

  try {
    const made = isVideo
      ? videoThumbnail(url, (seconds) => (durationSec = seconds), timeout.signal)
      : photoThumbnail(url);
    const tooLate = new Promise<PreparedThumbnail>((resolve) => {
      timer = setTimeout(
        () => {
          resolve({ blob: null });
          timeout.abort();
        },
        !isVideo
          ? PHOTO_TIMEOUT_MS
          : lastVideoFailed
            ? NEXT_VIDEO_TIMEOUT_MS
            : VIDEO_TIMEOUT_MS,
      );
    });
    const { blob } = await Promise.race([made, tooLate]);
    if (isVideo) lastVideoFailed = blob === null;
    return { blob, durationSec };
  } catch {
    return { blob: null, durationSec };
  } finally {
    clearTimeout(timer);
    URL.revokeObjectURL(url);
  }
}

/** For a video that is in the album already. Null when this device cannot make one. */
export async function createVideoPreview(url: string, signal: AbortSignal): Promise<Blob | null> {
  if (signal.aborted) return null;
  // `AbortSignal.any` is missing on iPhones from before iOS 17.4.
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), ALBUM_VIDEO_TIMEOUT_MS);
  signal.addEventListener('abort', () => stop.abort());
  try {
    return (await videoThumbnail(url, () => undefined, stop.signal)).blob;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}
