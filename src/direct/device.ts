import { useSyncExternalStore } from 'react';
import { DIRECT } from './serve';

/**
 * Whether this device loads encrypted photos and videos from Google Drive itself. Then their
 * addresses carry a mark, and the service worker answers those (serve.ts). Where there is no
 * worker, as in LINE's own browser on an iPhone, the server answers them as if there were no mark.
 */

export type ToWorker = 'forget';
/** Bytes that came from Drive. */
export interface FromWorker {
  direct: number;
}

/** After videos had to come from the server once, they do for a day. */
const TROUBLE_MS = 24 * 3600_000;
const TROUBLE = 'omohide.direct-video-trouble';

let on = false;
let bytes = 0;
let listening = false;
const listeners = new Set<() => void>();

const workers = () =>
  typeof navigator === 'undefined' ? undefined : (navigator.serviceWorker ?? undefined);

/** Call it before posts are loaded. */
export function setUp(allowed: boolean): void {
  const container = workers();
  on = allowed && container !== undefined;
  if (!on || !container) {
    forget();
    return;
  }
  if (!listening) {
    listening = true;
    container.addEventListener('message', ({ data }: MessageEvent<Partial<FromWorker> | null>) => {
      if (typeof data?.direct !== 'number') return;
      bytes += data.direct;
      for (const listener of listeners) listener();
    });
    container.startMessages();
  }
  // Until it runs, and if it never does, the server answers.
  void container.register('/sw.js').catch(() => undefined);
}

/** The worker lets go of everything that opens a file. */
export function forget(): void {
  on = false;
  const container = workers();
  const message: ToWorker = 'forget';
  void container
    ?.getRegistration()
    .then((registration) => registration?.active?.postMessage(message))
    .catch(() => undefined);
}

export const usesDrive = () => on;

/** The address of an original, to load from Drive when that is possible. */
export function fromDrive(url: string): string {
  return on ? `${url}${url.includes('?') ? '&' : '?'}${DIRECT}=1` : url;
}

const MARK = new RegExp(`[?&]${DIRECT}=1$`);
export const isFromDrive = (url: string) => MARK.test(url);
export const fromServer = (url: string) => url.replace(MARK, '');

/** The address to play. */
export function videoSource(url: string): string {
  return isFromDrive(url) && hadTrouble() ? fromServer(url) : url;
}

function hadTrouble(): boolean {
  try {
    const since = Date.now() - Number(localStorage.getItem(TROUBLE) ?? 0);
    return since >= 0 && since < TROUBLE_MS;
  } catch {
    return false;
  }
}

/** A video that did not play from Drive did from the server. */
export function noteTrouble(): void {
  try {
    localStorage.setItem(TROUBLE, String(Date.now()));
  } catch {
    // Then the next one tries Drive first again.
  }
}

/** So much came from Drive since this page was opened. */
export const useBytesFromDrive = () =>
  useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => bytes,
    () => 0,
  );
