/** What this browser remembers about notifications. Private browsing may refuse to keep it. */
type Fact =
  /** Turned on here, and not off again. */
  | 'on'
  /** The invitation was closed. */
  | 'declined'
  /** The saved album has opened the guide by itself once. */
  | 'greeted'
  /** What to open once the person is signed in. */
  | 'wish';

const keyOf = (fact: Fact) => `omohide.notify.${fact}`;

export function recall(fact: Fact): string | null {
  try {
    return localStorage.getItem(keyOf(fact));
  } catch {
    return null;
  }
}

export function remember(fact: Fact, value: string | null): void {
  try {
    if (value === null) localStorage.removeItem(keyOf(fact));
    else localStorage.setItem(keyOf(fact), value);
  } catch {
    // Then it asks again next time.
  }
}

/** Links that lead to the guide or the number. Logging in with LINE drops them from the address. */
export function rememberWish(): void {
  const params = new URLSearchParams(window.location.search);
  const wish = ['guide', 'number'].find((name) => params.has(name));
  if (!wish) return;
  remember('wish', wish);
  for (const name of [wish, 'openExternalBrowser']) params.delete(name);
  const rest = params.toString();
  window.history.replaceState({}, '', rest ? `/?${rest}` : '/');
}

/** Opens outside LINE and goes on there. */
export const OUTSIDE_LINE = '/?guide=1&openExternalBrowser=1';

/** Opens Safari from the saved album, which would open an ordinary link in itself. */
export function numberInSafari(): string {
  return `x-safari-${window.location.origin}/?number=1`;
}
