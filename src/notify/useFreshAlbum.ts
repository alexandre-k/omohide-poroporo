import { useEffect, useRef, useState } from 'react';
import { isTopDialogOpen } from '../components/TopDialog';
import { buildOf, isNewVersionOut } from '../newVersion';
import { browserFacts } from './place';

const STALE_AFTER_MS = 10 * 60 * 1000;
/** Shorter than this, somebody only looked something up and expects the page as it was. */
const AWAY_MS = 60 * 1000;
const LOOK_EVERY_MS = 10 * 60 * 1000;

/**
 * Phones keep a page for days, as it was left, and would go on with an old version of the album.
 * So it loads again when somebody comes back and there is a new version, unless they are in the
 * middle of something. Returns true while a new version waits for them to load it themselves.
 *
 * The saved album has no reload button, so it also loads again to show what is new in it.
 */
export function useFreshAlbum(isBusy: () => boolean): boolean {
  const [newVersion, setNewVersion] = useState(false);
  const busy = useRef(isBusy);

  useEffect(() => {
    busy.current = isBusy;
  }, [isBusy]);

  useEffect(() => {
    const running = buildOf(document.head.innerHTML);
    let leftAt = Date.now();
    let gone = false;

    const isFree = () =>
      !busy.current() && !isTopDialogOpen() && !document.activeElement?.matches('input, textarea');

    const look = async (awayMs: number) => {
      if (!(await isNewVersionOut(running)) || gone) return;
      if (awayMs > AWAY_MS && !document.hidden && isFree()) window.location.reload();
      else setNewVersion(true);
    };

    const handleChange = () => {
      if (document.hidden) {
        leftAt = Date.now();
        return;
      }
      const awayMs = Date.now() - leftAt;
      if (browserFacts().standalone && awayMs > STALE_AFTER_MS && isFree()) {
        window.location.reload();
      } else {
        void look(awayMs);
      }
    };

    void look(0);
    const timer = setInterval(() => {
      if (!document.hidden) void look(0);
    }, LOOK_EVERY_MS);
    document.addEventListener('visibilitychange', handleChange);
    return () => {
      gone = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', handleChange);
    };
  }, []);

  return newVersion;
}
