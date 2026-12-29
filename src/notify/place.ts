/** Where the album is open right now, which decides the next step towards notifications. */
export type Place =
  /** LINE's own browser, which can neither notify nor save to the home screen. */
  | { kind: 'line' }
  /** An iPhone or iPad browser: notifications need the album on the home screen first. */
  | { kind: 'save'; via: SaveVia }
  /** Notifications can be turned on right here. On Apple: in the album on the home screen. */
  | { kind: 'here'; onApple: boolean }
  /** Too old, or some other app's browser. Nothing to offer. */
  | { kind: 'none' };

/**
 * The way to "ホーム画面に追加", after Apple's iPhone guides for iOS 18, 26 and 27.
 * page-menu: the button with three lines, left in the address bar. more: the "…" on the right.
 */
export type SaveVia = 'page-menu' | 'more' | 'share-bottom' | 'share-top';

export interface BrowserFacts {
  userAgent: string;
  touchPoints: number;
  /** Opened from its own icon, without the browser around it. */
  standalone: boolean;
  /** The browser has everything that notifications need. */
  canPush: boolean;
}

export function isAppleMobile({ userAgent, touchPoints }: BrowserFacts): boolean {
  // An iPad says it is a Mac, but no Mac has a touch screen.
  return /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && touchPoints > 1);
}

export function isSavedOnApple(facts: BrowserFacts): boolean {
  return facts.standalone && isAppleMobile(facts);
}

export function findPlace(facts: BrowserFacts): Place {
  const { userAgent, standalone, canPush } = facts;
  if (/ Line\//.test(userAgent)) return { kind: 'line' };
  const onApple = isAppleMobile(facts);
  if (!onApple || standalone) return canPush ? { kind: 'here', onApple } : { kind: 'none' };

  const [, major = 99, minor = 0] = (/ OS (\d+)_(\d+)/.exec(userAgent) ?? []).map(Number);
  if (major < 16 || (major === 16 && minor < 4)) return { kind: 'none' };
  if (/ CriOS\//.test(userAgent)) return { kind: 'save', via: 'share-top' };

  const safari = / Version\/(\d+)[\d.]* .*Safari\//.exec(userAgent);
  if (!safari || / (FxiOS|EdgiOS|OPT|GSA|DuckDuckGo)\//.test(userAgent)) return { kind: 'none' };
  if (!/iPhone|iPod/.test(userAgent)) return { kind: 'save', via: 'share-top' };
  const version = Number(safari[1]);
  if (version >= 27) return { kind: 'save', via: 'page-menu' };
  return { kind: 'save', via: version === 26 ? 'more' : 'share-bottom' };
}

export function browserFacts(): BrowserFacts {
  return {
    userAgent: navigator.userAgent,
    touchPoints: navigator.maxTouchPoints,
    standalone:
      (navigator as { standalone?: boolean }).standalone === true ||
      window.matchMedia('(display-mode: standalone)').matches,
    canPush: 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window,
  };
}
