import { apiUrl } from '../api/client';

export interface WayBack {
  browser: 'Safari' | 'Chrome';
  /** Opens LINE's answer in that browser, which alone can finish the login. */
  url: string;
}

/**
 * On an iPhone the LINE app opens its answer in the default browser, wherever the login started.
 * The server then sends that browser here, with the answer behind the `#`.
 */
export function findWayBack(href: string): WayBack | null {
  const page = new URL(href);
  const name = page.searchParams.get('return_to');
  if (name !== 'safari' && name !== 'chrome') return null;

  // Only LINE's answer is passed on, and only to our own address.
  const answer = new URLSearchParams(page.hash.slice(1));
  const callback = new URL(apiUrl('/api/auth/line/callback'), page.origin);
  for (const key of ['code', 'error', 'state']) {
    const value = answer.get(key);
    if (value !== null) callback.searchParams.set(key, value);
  }
  if (!callback.searchParams.has('state')) return null;
  callback.searchParams.set('passed_on', '1');

  return name === 'safari'
    ? { browser: 'Safari', url: `x-safari-${callback.href}` }
    : { browser: 'Chrome', url: callback.href.replace(/^http/, 'googlechrome') };
}
