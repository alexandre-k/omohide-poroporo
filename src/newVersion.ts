/** The build that a page starts, like /assets/index-a4J9JZ9D.js. Null for the development server. */
export function buildOf(html: string): string | null {
  return /\/assets\/index-[\w-]+\.js/.exec(html)?.[0] ?? null;
}

/**
 * The build on the server, when it is not the one that is running. Null when it cannot tell, like
 * without a connection or while the server restarts.
 */
export async function findNewVersion(running: string | null): Promise<string | null> {
  if (!running) return null;
  try {
    const res = await fetch('/', { cache: 'no-store' });
    const served = res.ok ? buildOf(await res.text()) : null;
    return served === running ? null : served;
  } catch {
    return null;
  }
}

const LOADED = 'omohide.loaded';
const ONCE_IN_MS = 10 * 60 * 1000;

/**
 * Whether the page may load again by itself to get this build. Only once in ten minutes for each
 * build: when the old one comes back all the same, the page would otherwise load in a circle.
 */
export function mayLoad(build: string, now = Date.now()): boolean {
  try {
    const loaded: Record<string, number> = JSON.parse(sessionStorage.getItem(LOADED) ?? '{}');
    if (now - (loaded[build] ?? -Infinity) < ONCE_IN_MS) return false;
    sessionStorage.setItem(LOADED, JSON.stringify({ ...loaded, [build]: now }));
    return true;
  } catch {
    // Nothing would stop the circle.
    return false;
  }
}
