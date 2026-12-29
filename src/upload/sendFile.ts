import { ApiError, api, uploadBlobWithProgress, type InitUploadResponse } from '../api/client';
import { connection } from './connection';
import { EncryptedFile } from './encrypt';

/** Waits before the next try, while nothing gets through. */
const RETRY_DELAYS_MS = [1_000, 3_000, 8_000, 20_000];
/** Tries without a single byte arriving at Drive before the file goes through our server. */
const TRIES_BEFORE_FALLBACK = 2;
/** Our server passes a file on to Drive before it answers, and a video sent twice costs more. */
const STALE_VIA_SERVER_MS = 60_000;

/** Whether this browser ever got a file to Drive by itself. */
let directWorks = false;

/**
 * After a failed try: waits until the next one makes sense. A try that was cut short by a lost
 * connection or a locked phone does not count, so waiting for the network never uses them up.
 * Says whether the try counted, and throws the error when no try is left.
 */
async function beforeNextTry(
  err: unknown,
  { failures, seen, signal }: { failures: number; seen: number; signal?: AbortSignal },
  retries = RETRY_DELAYS_MS.length,
): Promise<boolean> {
  const counts =
    !document.hidden && (await connection.works()) && connection.interruptions === seen;
  if (signal?.aborted || (counts && failures >= retries)) throw err;
  await connection.whenBack(signal);
  if (signal?.aborted) throw err;
  await new Promise((resolve) => setTimeout(resolve, RETRY_DELAYS_MS[counts ? failures : 0]));
  if (signal?.aborted) throw err;
  return counts;
}

/** Nothing starts while it is known that nothing gets through. */
async function clearRoad(signal?: AbortSignal): Promise<number> {
  if (connection.getTrouble()) await connection.whenBack(signal);
  if (signal?.aborted) throw new Error('中止しました。');
  return connection.interruptions;
}

/**
 * Runs a request again while the connection or the server is in trouble. `signal` ends the
 * waiting; a request that is under way is still heard out unless it listens to its own signal.
 */
export async function withRetries<T>(
  run: (signal?: AbortSignal) => Promise<T>,
  signal?: AbortSignal,
  retries?: number,
): Promise<T> {
  for (let failures = 0; ; ) {
    const seen = await clearRoad(signal);
    try {
      return await connection.during((attempt) => run(attempt.signal), signal);
    } catch (err) {
      if (signal?.aborted || isFinal(err)) throw err;
      if (await beforeNextTry(err, { failures, seen, signal }, retries)) failures += 1;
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
    const seen = await clearRoad(signal);
    try {
      if (ask) {
        // Drive does not tell other sites how far it got, so the server asks it.
        const state = await connection.during(() => api.resumeUpload(upload_id), signal);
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
      const from = received;
      await connection.during(
        (attempt) =>
          uploadBlobWithProgress(
            target,
            body,
            direct && sealed ? 'application/octet-stream' : mimeType,
            (sent) => {
              attempt.alive();
              report(from + sent);
            },
            {
              signal: attempt.signal,
              contentRange: direct ? `bytes ${from}-${end - 1}/${size}` : undefined,
              partial,
            },
          ),
        signal,
        direct ? undefined : STALE_VIA_SERVER_MS,
      );
      directWorks ||= direct;
      if (!partial) return;
      // If Drive kept less than that, it refuses the next part, and the server asks it.
      received = end;
    } catch (err) {
      // An answer from Drive itself only says that this address is used up.
      const fromDrive = direct && !ask;
      if (signal?.aborted || (isFinal(err) && !fromDrive)) throw err;
      if (await beforeNextTry(err, { failures, seen, signal })) failures += 1;
      ask = direct;
    }
  }
}
