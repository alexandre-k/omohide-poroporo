export interface PreparedThumbnail {
  blob: Blob | null;
  durationSec?: number;
}

const MAX_THUMB_DIM = 640;

function canvasToWebpBlob(canvas: HTMLCanvasElement): Promise<Blob | null> {
  return new Promise((resolve) => {
    canvas.toBlob((blob) => resolve(blob), 'image/webp', 0.8);
  });
}

export async function createMediaThumbnail(file: File): Promise<PreparedThumbnail> {
  const isVideo = file.type.startsWith('video/');
  const objectUrl = URL.createObjectURL(file);

  try {
    if (isVideo) {
      return await new Promise<PreparedThumbnail>((resolve) => {
        const video = document.createElement('video');
        video.preload = 'metadata';
        video.muted = true;
        video.playsInline = true;
        video.src = objectUrl;

        video.onloadeddata = () => {
          const durationSec = Number.isFinite(video.duration)
            ? Math.max(1, Math.round(video.duration))
            : undefined;
          const seekTo = Math.min(0.5, (video.duration || 0) / 2);
          video.currentTime = seekTo;
          video.onseeked = async () => {
            const scale = Math.min(
              1,
              MAX_THUMB_DIM / Math.max(video.videoWidth || 1, video.videoHeight || 1),
            );
            const canvas = document.createElement('canvas');
            canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
            canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
            const ctx = canvas.getContext('2d');
            if (!ctx) {
              resolve({ blob: null, durationSec });
              return;
            }
            ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
            resolve({ blob: await canvasToWebpBlob(canvas), durationSec });
          };
        };

        video.onerror = () => resolve({ blob: null });
      });
    }

    return await new Promise<PreparedThumbnail>((resolve) => {
      const img = new Image();
      img.onload = async () => {
        const scale = Math.min(1, MAX_THUMB_DIM / Math.max(img.width || 1, img.height || 1));
        const canvas = document.createElement('canvas');
        canvas.width = Math.max(1, Math.round(img.width * scale));
        canvas.height = Math.max(1, Math.round(img.height * scale));
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          resolve({ blob: null });
          return;
        }
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        resolve({ blob: await canvasToWebpBlob(canvas) });
      };
      img.onerror = () => resolve({ blob: null });
      img.src = objectUrl;
    });
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}
