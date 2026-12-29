export interface PreparedThumbnail {
  blob: Blob | null;
  durationSec?: number;
}

const MAX_THUMB_DIM = 640;
/** After this long the file goes without a preview picture. */
const PHOTO_TIMEOUT_MS = 15_000;
const VIDEO_TIMEOUT_MS = 10_000;
/** After a video without a picture, the next ones get less: with many the waits would add up. */
const NEXT_VIDEO_TIMEOUT_MS = 2_500;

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

async function drawThumbnail(
  source: HTMLImageElement | HTMLVideoElement,
  width: number,
  height: number,
): Promise<Blob | null> {
  const scale = Math.min(1, MAX_THUMB_DIM / Math.max(width, height, 1));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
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

async function photoThumbnail(url: string): Promise<PreparedThumbnail> {
  const img = new Image();
  await new Promise((resolve, reject) => {
    img.onload = resolve;
    img.onerror = reject;
    img.src = url;
  });
  return { blob: await drawThumbnail(img, img.width, img.height) };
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

  return new Promise<PreparedThumbnail>((resolve, reject) => {
    let drawing = false;
    let seekTo = 0;

    // Safari on iOS stops after the metadata of a video that never played: no `loadeddata`, no
    // picture. So the seek starts at `loadedmetadata`, a muted play() makes it load a frame, and
    // the first event with a frame at the right place wins.
    const draw = () => {
      if (drawing || video.readyState < 2 || video.currentTime < seekTo - 0.1) return;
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
