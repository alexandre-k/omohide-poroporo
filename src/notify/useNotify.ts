import { useCallback, useEffect, useMemo, useState } from 'react';
import { recall, remember, rememberWish } from './memory';
import { findOffer } from './offer';
import { browserFacts, findPlace, isSavedOnApple, type Place } from './place';
import { keepOn, prepare, pushApi, turnOff, turnOn, type PushStatus } from './push';

/** guide: how to turn notifications on. number: what the saved album asks for. */
export type NotifyView = 'guide' | 'number';

/** off: could be turned on. blocked: the person refused, and only the settings can undo that. */
export type NotifyState = 'off' | 'on' | 'blocked';

export interface Notify {
  place: Place;
  state: NotifyState;
  /** Offer it on the timeline. */
  invited: boolean;
  /** Offer it on the notifications screen: it is not set up yet, or no longer. */
  offered: boolean;
  view: NotifyView | null;
  open: (view: NotifyView) => void;
  close: () => void;
  decline: () => void;
  /** Null until the button may be pressed. */
  allow: (() => Promise<void>) | null;
  stop: () => Promise<void>;
}

// Before anything else changes the address.
rememberWish();

/** Null while nobody is signed in, and wherever there is nothing to offer. */
export function useNotify(memberId: string | null): Notify | null {
  const [facts] = useState(browserFacts);
  const place = useMemo(() => findPlace(facts), [facts]);
  const [status, setStatus] = useState<PushStatus | null>(null);
  const [worker, setWorker] = useState<ServiceWorkerRegistration | null>(null);
  const [state, setState] = useState<NotifyState>('off');
  const [lost, setLost] = useState(false);
  const [declined, setDeclined] = useState(() => recall('declined') !== null);
  const [view, setView] = useState<NotifyView | null>(null);

  useEffect(() => {
    if (!memberId) return;
    let current = true;
    const start = async () => {
      const loaded = await pushApi.status();
      let now: NotifyState = 'off';
      if (place.kind === 'here') {
        const allowed = recall('on') !== null && (await keepOn(loaded.key));
        if (allowed) now = 'on';
        else if (Notification.permission === 'denied') now = 'blocked';
        else {
          const ready = await prepare();
          if (current) setWorker(ready);
        }
      }
      if (!current) return;
      setState(now);
      setLost(now !== 'on' && recall('on') !== null);
      setStatus(loaded);

      const wish = recall('wish');
      remember('wish', null);
      // Somebody who has just saved the album came here to go on with the guide.
      const isFirstVisit = isSavedOnApple(facts) && recall('greeted') === null;
      if (isFirstVisit) remember('greeted', 'yes');
      if (wish === 'number') setView('number');
      else if (now === 'off' && place.kind !== 'none' && (wish === 'guide' || isFirstVisit)) {
        setView('guide');
      }
    };
    // The album works without it, and the messages keep coming the other way.
    start().catch(() => undefined);
    return () => {
      current = false;
      setStatus(null);
      setView(null);
    };
  }, [memberId, place, facts]);

  const key = status?.key;
  const allow = useMemo(
    () =>
      worker && key
        ? async () => {
            const allowed = await turnOn(worker, key);
            if (allowed) {
              remember('on', 'yes');
              setLost(false);
            }
            setState(allowed ? 'on' : Notification.permission === 'denied' ? 'blocked' : 'off');
          }
        : null,
    [worker, key],
  );
  const stop = useCallback(async () => {
    await turnOff();
    remember('on', null);
    remember('declined', 'yes');
    setDeclined(true);
    setState('off');
    setWorker(await prepare());
    // Another device may still have them.
    setStatus(await pushApi.status());
  }, []);

  if (!status) return null;
  const offer = findOffer({ place, state, lost, receiving: status.receiving, declined });
  return {
    place,
    state,
    invited: offer.onTimeline,
    offered: offer.onScreen,
    view,
    open: setView,
    close: () => setView(null),
    decline: () => {
      remember('on', null);
      remember('declined', 'yes');
      setLost(false);
      setDeclined(true);
    },
    allow,
    stop,
  };
}
