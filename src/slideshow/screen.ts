/** What the slideshow asks of the device. Everything here may be missing, above all on a TV. */

/** Taps and arrow keys on a remote end up here under many names. */
export type RemoteKey = 'left' | 'right' | 'up' | 'down' | 'ok' | 'back';

const KEYS: Record<string, RemoteKey> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
  Enter: 'ok',
  ' ': 'ok',
  MediaPlayPause: 'ok',
  MediaTrackPrevious: 'left',
  MediaTrackNext: 'right',
  Escape: 'back',
  GoBack: 'back',
  BrowserBack: 'back',
};

/** The back button of LG (461) and Samsung (10009) remotes has no name. */
const BACK_KEY_CODES = [461, 10009];

export function remoteKey(event: { key: string; keyCode: number }): RemoteKey | undefined {
  return KEYS[event.key] ?? (BACK_KEY_CODES.includes(event.keyCode) ? 'back' : undefined);
}

export function isTv(userAgent: string): boolean {
  return /Web0S|webOS\.TV|NetCast|Tizen|SMART-TV|SmartTV|BRAVIA|GoogleTV|Android TV|HbbTV|\bAFT[A-Z]/i.test(
    userAgent,
  );
}

type WebkitElement = HTMLElement & { webkitRequestFullscreen?: () => void };
type WebkitDocument = Document & {
  webkitFullscreenElement?: Element | null;
  webkitExitFullscreen?: () => void;
};

/** An iPhone has no full screen for pages; there the slideshow fills the browser window. */
export function enterFullscreen(element: WebkitElement): void {
  if (element.requestFullscreen) element.requestFullscreen().catch(() => undefined);
  else element.webkitRequestFullscreen?.();
}

export function canBeFullscreen(element: WebkitElement): boolean {
  return Boolean(element.requestFullscreen ?? element.webkitRequestFullscreen);
}

export function isFullscreen(): boolean {
  const doc = document as WebkitDocument;
  return Boolean(doc.fullscreenElement ?? doc.webkitFullscreenElement);
}

export function leaveFullscreen(): void {
  if (!isFullscreen()) return;
  const doc = document as WebkitDocument;
  if (doc.exitFullscreen) doc.exitFullscreen().catch(() => undefined);
  else doc.webkitExitFullscreen?.();
}

/** A low battery can take the lock away, or refuse it, until the device charges again. */
const ASK_AGAIN_MS = 60_000;

/** Keeps the screen on until the returned function is called. */
export function keepScreenOn(): () => void {
  let lock: WakeLockSentinel | undefined;
  let done = false;
  // The browser drops the lock whenever the page is out of sight.
  const ask = () => {
    if (done || document.visibilityState !== 'visible' || (lock && !lock.released)) return;
    navigator.wakeLock
      ?.request('screen')
      .then((granted) => {
        if (done) void granted.release();
        else lock = granted;
      })
      .catch(() => undefined);
  };
  ask();
  const timer = setInterval(ask, ASK_AGAIN_MS);
  document.addEventListener('visibilitychange', ask);
  return () => {
    done = true;
    clearInterval(timer);
    document.removeEventListener('visibilitychange', ask);
    void lock?.release();
  };
}

/** Moves the focus between the rows marked `data-row`, as a remote's arrow keys should. */
export function moveFocus(root: HTMLElement, key: RemoteKey): void {
  const rows = Array.from(root.querySelectorAll('[data-row]'))
    .map((row) => Array.from(row.querySelectorAll<HTMLButtonElement>('button')))
    .filter((row) => row.length > 0);
  const at = rows.findIndex((row) => row.some((button) => button === document.activeElement));
  if (at < 0) {
    rows[rows.length - 1]?.[0].focus();
    return;
  }
  if (key === 'left' || key === 'right') {
    const column = rows[at].findIndex((button) => button === document.activeElement);
    rows[at][column + (key === 'right' ? 1 : -1)]?.focus();
  } else {
    const row = rows[at + (key === 'down' ? 1 : -1)];
    const chosen = row?.find((button) => button.getAttribute('aria-pressed') === 'true');
    (chosen ?? row?.[0])?.focus();
  }
}
