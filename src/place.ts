import type { MemberId, ScreenId, ToastBanner } from './types';
import type { TimelineView } from './utils/timelineView';

/** Where somebody is in the album. */
export interface Place {
  screen: ScreenId;
  albumId: MemberId | null;
  view: TimelineView;
  toast: ToastBanner | null;
}

const KEY = 'omohide.place';
const LASTS_MS = 60 * 1000;

/** Call it before the page loads again by itself, so that it opens where it was. */
export function rememberPlace({ toast, ...place }: Place): void {
  // A button in it does something that only this page knows.
  const kept = toast && !toast.onAction ? toast : null;
  try {
    sessionStorage.setItem(KEY, JSON.stringify({ ...place, toast: kept, at: Date.now() }));
  } catch {
    // Then it opens at the start.
  }
}

/** Only once: the next time the album opens, it opens at the start. */
export function takePlace(): Place | null {
  try {
    const kept = JSON.parse(sessionStorage.getItem(KEY) ?? 'null');
    sessionStorage.removeItem(KEY);
    if (!kept || Date.now() - kept.at > LASTS_MS) return null;
    const { screen, albumId, view, toast } = kept;
    const jump = view.jump && {
      shown: new Date(view.jump.shown),
      ...(view.jump.missed && { missed: new Date(view.jump.missed) }),
    };
    return { screen, albumId, toast, view: { ...view, jump } };
  } catch {
    return null;
  }
}
