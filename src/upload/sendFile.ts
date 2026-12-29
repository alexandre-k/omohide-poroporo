import { ApiError, api, uploadBlobWithProgress, type InitUploadResponse } from '../api/client';
import { EncryptedFile } from './encrypt';

/** Waits before the next try, while nothing gets through. */
const RETRY_DELAYS_MS = [1_000, 3_000, 8_000, 20_000];
/** Tries without a single byte arriving at Drive before the file goes through our server. */
const TRIES_BEFORE_FALLBACK = 2;

/** Whether this browser ever got a file to Drive by itself. */
let directWorks = false;

/** Waits, and then for as long as the phone is locked or offline. */
async function pause(ms: number, signal?: AbortSignal): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, ms));
  while (!signal?.aborted && (document.hidden || !navigator.onLine)) {
    await new Promise<void>((resolve) => {
      const done = () => {
        document.removeEventListener('visibilitychange', done);
        window.removeEventListener('online', done);
        signal?.removeEventListener('abort', done);
        resolve();
      };
      document.addEventListener('visibilitychange', done);
      window.addEventListener('online', done);
      signal?.addEventListener('abort', done);
    });
  }
}

/** Runs a request again while the connection or the server is in trouble. */
export async function withRetries<T>(run: () => Promise<T>, signal?: AbortSignal): Promise<T> {
  for (let failures = 0; ; failures++) {
    try {
      return await run();
    } catch (err) {
      if (signal?.aborted || isFinal(err) || failures >= RETRY_DELAYS_MS.length) throw err;
      await pause(RETRY_DELAYS_MS[failures], signal);
      if (signal?.aborted) throw err;
    }
  }
}

/** The upload cannot go on; trying the same again would not help. */
export function isFinal(err: unknown): boolean {
  return (
    err instanceof ApiError && err.status >= 400 && err.status < 500 && ![408, 429].includes(err.status)
  );
}

/**
 * Sends a file to where the server said, and after a broken connection only what is missing.
 * Calling it again for the same upload goes on as well.
 */
export async function sendFile(
  { upload_id, media }: InitUploadResponse,
  file: File,
  mimeType: string,
  onProgress: (sentBytes: number) => void,
  signal?: AbortSignal,
  again = false,
): Promise<void> {
  let direct = media.mode === 'direct';
  // Drive counts the bytes of the encrypted file, a few more than the file has.
  const sealed = media.encryption && new EncryptedFile(file, media.encryption);
  const size = sealed ? sealed.size : file.size;
  const report = (bytes: number) => onProgress(Math.min(bytes, file.size));
  let target = media;
  let received = 0;
  /** As far as the server knows it from Drive. */
  let confirmed = 0;
  let failures = 0;
  let ask = again && direct;

  for (;;) {
    try {
      if (ask) {
        // Drive does not tell other sites how far it got, so the server asks it.
        const state = await api.resumeUpload(upload_id);
        if (state.stored) return;
        if (state.received > confirmed) {
          failures = 0;
          directWorks = true;
        }
        received = confirmed = state.received;
        target = { ...media, upload_url: state.upload_url ?? media.upload_url };
        ask = false;
      }
      if (direct && !received && !directWorks && failures >= TRIES_BEFORE_FALLBACK) {
        direct = false;
        target = { mode: 'proxy', upload_url: media.fallback_url! };
      }
      report(received);
      const body =
        direct && sealed ? await sealed.part(received) : received ? file.slice(received) : file;
      const end = received + body.size;
      const partial = direct && end < size;
      await uploadBlobWithProgress(
        target,
        body,
        direct && sealed ? 'application/octet-stream' : mimeType,
        (sent) => report(received + sent),
        {
          signal,
          contentRange: direct ? `bytes ${received}-${end - 1}/${size}` : undefined,
          partial,
        },
      );
      directWorks ||= direct;
      if (!partial) return;
      // If Drive kept less than that, it refuses the next part, and the server asks it.
      received = end;
    } catch (err) {
      // An answer from Drive itself only says that this address is used up.
      const fromDrive = direct && !ask;
      if (signal?.aborted || (isFinal(err) && !fromDrive)) throw err;
      if (failures >= RETRY_DELAYS_MS.length) throw err;
      await pause(RETRY_DELAYS_MS[failures], signal);
      if (signal?.aborted) throw err;
      failures += 1;
      ask = direct;
    }
  }
}
