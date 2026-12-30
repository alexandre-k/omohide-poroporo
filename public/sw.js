// Shows the album's notifications (server/src/push/mod.rs). It keeps no copies of pages or
// photos, so the album always comes fresh from the server.

try {
  // Loads encrypted photos and videos from Google Drive (src/direct/worker.ts).
  importScripts('/media-sw.js');
} catch {
  // Then they come through the server, and notifications work as ever.
}

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

self.addEventListener('push', (event) => {
  // iPhones from iOS 18.4 hand over a finished notification and show it by themselves.
  const finished = event.notification;
  const message = finished ?? readMessage(event.data);
  event.waitUntil(
    Promise.allSettled([
      finished ? undefined : show(message),
      confirmReceipt(message.data?.receipt),
    ]),
  );
});

function readMessage(data) {
  try {
    return data.json().notification;
  } catch {
    // A push that shows nothing costs the album its permission.
    return { title: '新しいお知らせがあります', data: { url: '/' } };
  }
}

function show({ title, body, lang, tag, data }) {
  return self.registration.showNotification(title, {
    body,
    lang,
    tag,
    data,
    icon: '/icon-192.png',
  });
}

// Until the phone does this, its owner keeps getting messages the other way.
function confirmReceipt(receipt) {
  if (!receipt) return undefined;
  return fetch(`/api/push/received/${receipt}`, {
    method: 'POST',
    // The iPhone holds the notification back until this is over.
    signal: AbortSignal.timeout(4000),
  });
}

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil(open(event.notification.data?.url ?? '/'));
});

async function open(url) {
  const [album] = await self.clients.matchAll({ type: 'window' });
  if (album) {
    try {
      await album.focus();
      return await album.navigate(url);
    } catch {
      // Some browsers refuse one or the other.
    }
  }
  return self.clients.openWindow(url);
}
