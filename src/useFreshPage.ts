import { useEffect, useRef, useState } from 'react';
import { isTopDialogOpen } from './components/TopDialog';
import { buildOf, findNewVersion, mayLoad } from './newVersion';
import { browserFacts } from './notify/place';

const STALE_AFTER_MS = 10 * 60 * 1000;
const LOOK_EVERY_MS = 10 * 60 * 1000;
/** Nobody has touched the page for this long, so nobody minds when it loads again. */
const IDLE_MS = 60 * 1000;
const WAIT_MS = 3000;

interface FreshPage {
  /** Something is under way that would be lost, and that the page itself does not show. */
  isBusy: () => boolean;
  /** Changes when somebody goes to another screen. */
  screen?: string;
  /** Just before it loads the new version. */
  onLoad?: () => void;
}

/**
 * Phones keep a page for days, as it was left, and would go on with an old version. So whenever
 * somebody opens it or comes back, it looks for a new version and loads it. While that would lose
 * something, it waits until they are done or go to another screen. Returns true while it waits, or
 * when it could not load the new version by itself.
 *
 * The saved album has no reload button, so it also loads again to show what is new in it.
 */
export function useFreshPage({ isBusy, screen, onLoad }: FreshPage): boolean {
  const [waiting, setWaiting] = useState(false);
  const latest = useRef({ isBusy, onLoad });
  const loadNow = useRef<() => boolean>(() => false);

  useEffect(() => {
    latest.current = { isBusy, onLoad };
  });

  useEffect(() => {
    const running = buildOf(document.head.innerHTML);
    let found: string | null = null;
    let wasFree = false;
    let looking = false;
    let loadWhenFound = false;
    let leftAt = Date.now();
    let touchedAt = Date.now();
    let leavingAt = -Infinity;
    let gone = false;

    // A notification may be opening its photo at this moment, and that loads the page too.
    const isFree = () =>
      !document.hidden &&
      Date.now() - leavingAt > 10_000 &&
      !latest.current.isBusy() &&
      !isPageBusy();

    const load = () => {
      if (gone || !found || !isFree() || !mayLoad(found)) return false;
      latest.current.onLoad?.();
      window.location.reload();
      return true;
    };
    loadNow.current = load;

    const look = async (mayInterrupt: boolean) => {
      loadWhenFound ||= mayInterrupt;
      if (looking) return;
      looking = true;
      found = await findNewVersion(running);
      looking = false;
      const now = loadWhenFound;
      loadWhenFound = false;
      if (gone || (now && load())) return;
      wasFree = isFree();
      setWaiting(found !== null);
    };

    const handleReturn = () => void look(true);
    const handleChange = () => {
      if (document.hidden) {
        leftAt = Date.now();
      } else if (
        browserFacts().standalone &&
        Date.now() - leftAt > STALE_AFTER_MS &&
        isFree()
      ) {
        window.location.reload();
      } else {
        handleReturn();
      }
    };
    const handleRestored = (e: PageTransitionEvent) => {
      if (e.persisted) handleReturn();
    };
    const handleTouch = () => {
      touchedAt = Date.now();
    };
    const handleLeaving = () => {
      leavingAt = Date.now();
    };

    handleReturn();
    const looks = setInterval(() => {
      if (!document.hidden) void look(Date.now() - touchedAt > IDLE_MS);
    }, LOOK_EVERY_MS);
    const waits = setInterval(() => {
      if (!found) return;
      const free = isFree();
      if (free && !wasFree) load();
      wasFree = free;
    }, WAIT_MS);
    document.addEventListener('visibilitychange', handleChange);
    window.addEventListener('focus', handleReturn);
    window.addEventListener('pageshow', handleRestored);
    window.addEventListener('beforeunload', handleLeaving);
    const touches = ['pointerdown', 'keydown', 'scroll'] as const;
    for (const type of touches) {
      window.addEventListener(type, handleTouch, { capture: true, passive: true });
    }
    return () => {
      gone = true;
      clearInterval(looks);
      clearInterval(waits);
      document.removeEventListener('visibilitychange', handleChange);
      window.removeEventListener('focus', handleReturn);
      window.removeEventListener('pageshow', handleRestored);
      window.removeEventListener('beforeunload', handleLeaving);
      for (const type of touches) {
        window.removeEventListener(type, handleTouch, { capture: true });
      }
    };
  }, []);

  useEffect(() => {
    loadNow.current();
  }, [screen]);

  return waiting;
}

/** An open dialog or photo, typed text, chosen photos or a video that plays. */
function isPageBusy(): boolean {
  if (isTopDialogOpen() || document.querySelector('[role=dialog], [data-chosen]')) return true;
  if (document.activeElement?.matches('input, textarea')) return true;
  const fields = document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(
    'textarea, input:not([type=checkbox], [type=radio], [type=range], [type=file])',
  );
  if ([...fields].some((field) => field.value !== '')) return true;
  return [...document.querySelectorAll('video')].some((video) => !video.paused);
}
