import type { FromWorker, ToWorker } from './device';
import { DirectMedia } from './serve';

/** Runs in the album's service worker, which loads it as /media-sw.js (public/sw.js). */

interface FetchEvent extends Event {
  request: Request;
  respondWith: (answer: Promise<Response>) => void;
}
interface Clients {
  matchAll: () => Promise<Array<{ postMessage: (message: FromWorker) => void }>>;
}

const clients = (globalThis as unknown as { clients: Clients }).clients;

const media = new DirectMedia({
  origin: location.origin,
  fetch: (url, init) => fetch(url, init),
  now: () => Date.now(),
  wait: (ms) => new Promise((done) => setTimeout(done, ms)),
  onDirect: (bytes) =>
    void clients.matchAll().then((pages) => {
      for (const page of pages) page.postMessage({ direct: bytes });
    }),
  // Safari and every browser on an iPhone. The others are Chrome's relatives and Firefox.
  readsAhead: !/Chrome|Firefox/.test(navigator.userAgent),
});

addEventListener('fetch', (event) => {
  const { request, respondWith } = event as FetchEvent;
  const answer = media.answer(request);
  if (answer) respondWith.call(event, answer);
});

addEventListener('message', (event) => {
  if ((event as MessageEvent<ToWorker>).data === 'forget') media.forget();
});
