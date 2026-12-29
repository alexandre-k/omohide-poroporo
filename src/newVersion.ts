/** The build that a page starts, like /assets/index-a4J9JZ9D.js. Null for the development server. */
export function buildOf(html: string): string | null {
  return /\/assets\/index-[\w-]+\.js/.exec(html)?.[0] ?? null;
}

/**
 * Whether the server has another version than the one that is running. Says no when it cannot
 * tell, like without a connection or while the server restarts.
 */
export async function isNewVersionOut(running: string | null): Promise<boolean> {
  if (!running) return false;
  try {
    const res = await fetch('/', { cache: 'no-store' });
    const served = res.ok ? buildOf(await res.text()) : null;
    return served !== null && served !== running;
  } catch {
    return false;
  }
}
