import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

// Runs public/sw.js, which no build step touches, in a pretend phone.
function phone({ online = true, open = [] as object[] } = {}) {
  const handlers: Record<string, (event: object) => void> = {};
  const shown: Array<{ title: string; options: Record<string, unknown> }> = [];
  const requests: string[] = [];
  const opened: string[] = [];
  const self = {
    addEventListener: (name: string, handler: (event: object) => void) => {
      handlers[name] = handler;
    },
    skipWaiting: async () => undefined,
    clients: {
      claim: async () => undefined,
      matchAll: async () => open,
      openWindow: async (url: string) => void opened.push(url),
    },
    registration: {
      showNotification: async (title: string, options: Record<string, unknown>) =>
        void shown.push({ title, options }),
    },
  };
  const fetch = async (url: string, init: { method: string }) => {
    requests.push(`${init.method} ${url}`);
    if (!online) throw new TypeError('offline');
  };
  vm.runInNewContext(readFileSync('public/sw.js', 'utf8'), { self, fetch, AbortSignal });
  const fire = async (name: string, event: object) => {
    let done: Promise<unknown> | undefined;
    handlers[name]({ ...event, waitUntil: (work: Promise<unknown>) => (done = work) });
    await done;
  };
  return { fire, shown, requests, opened };
}

// As server/src/push/mod.rs sends it.
const notification = {
  title: 'はなこが写真を追加しました',
  body: 'タップすると、アルバムが開きます。',
  lang: 'ja',
  tag: 'm-1',
  data: { url: 'https://album.test/?moment=m-1', receipt: 'abc' },
};
const asData = (json: () => unknown) => ({ data: { json } });

test('shows a notification and tells the server', async () => {
  const { fire, shown, requests } = phone();
  await fire('push', asData(() => ({ web_push: 8030, notification })));
  assert.equal(shown.length, 1);
  assert.equal(shown[0].title, notification.title);
  assert.equal(shown[0].options.body, notification.body);
  assert.equal(shown[0].options.tag, 'm-1');
  assert.deepEqual(requests, ['POST /api/push/received/abc']);
});

test('leaves the showing to an iPhone that does it itself, but still tells the server', async () => {
  const { fire, shown, requests } = phone();
  await fire('push', { data: null, notification });
  assert.equal(shown.length, 0);
  assert.deepEqual(requests, ['POST /api/push/received/abc']);
});

test('shows something even without a connection or with a message it cannot read', async () => {
  const offline = phone({ online: false });
  await offline.fire('push', asData(() => ({ notification })));
  assert.equal(offline.shown.length, 1);

  const garbled = phone();
  await garbled.fire('push', asData(() => JSON.parse('{')));
  await garbled.fire('push', { data: null });
  assert.equal(garbled.shown.length, 2);
  assert.deepEqual(garbled.requests, []);
});

test('a tap goes to the photo, in the open album or a new one', async () => {
  const tap = { notification: { ...notification, close: () => undefined } };
  const closed = phone();
  await closed.fire('notificationclick', tap);
  assert.deepEqual(closed.opened, [notification.data.url]);

  const went: string[] = [];
  const album = {
    focus: async () => undefined,
    navigate: async (url: string) => void went.push(url),
  };
  const already = phone({ open: [album] });
  await already.fire('notificationclick', tap);
  assert.deepEqual([went, already.opened], [[notification.data.url], []]);

  album.navigate = async () => {
    throw new TypeError('not allowed');
  };
  await already.fire('notificationclick', tap);
  assert.deepEqual(already.opened, [notification.data.url]);
});
