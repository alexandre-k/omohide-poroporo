import { useEffect } from 'react';
import { isTopDialogOpen } from '../components/TopDialog';
import { browserFacts } from './place';

const STALE_AFTER_MS = 10 * 60 * 1000;

/**
 * The saved album has no reload button, and the phone keeps showing the page as it was left. So
 * it loads again when somebody comes back after a while and is not in the middle of something.
 */
export function useFreshAlbum(isBusy: () => boolean): void {
  useEffect(() => {
    if (!browserFacts().standalone) return;
    let leftAt = 0;
    const handleChange = () => {
      if (document.hidden) {
        leftAt = Date.now();
      } else if (
        leftAt > 0 &&
        Date.now() - leftAt > STALE_AFTER_MS &&
        !isBusy() &&
        !isTopDialogOpen() &&
        !document.activeElement?.matches('input, textarea')
      ) {
        window.location.reload();
      }
    };
    document.addEventListener('visibilitychange', handleChange);
    return () => document.removeEventListener('visibilitychange', handleChange);
  }, [isBusy]);
}
