import type { Place } from './place';
import type { NotifyState } from './useNotify';

export interface OfferFacts {
  place: Place;
  state: NotifyState;
  /** Was on here, but the phone or browser no longer allows it. */
  lost: boolean;
  /** Notifications already reach this person, on this device or another one. */
  receiving: boolean;
  declined: boolean;
}

export interface Offer {
  /** At the top of the notifications screen. */
  onScreen: boolean;
  /** Above the photos. */
  onTimeline: boolean;
}

/** Once notifications are set up nothing offers them again, until a device loses them. */
export function findOffer({ place, state, lost, receiving, declined }: OfferFacts): Offer {
  if (place.kind === 'none' || state === 'on') return { onScreen: false, onTimeline: false };
  if (lost) return { onScreen: true, onTimeline: true };
  return {
    onScreen: !receiving,
    onTimeline: !receiving && !declined && state === 'off',
  };
}
