import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { keepOn, toBase64Url, turnOn } from './push';

const KEY = toBase64Url(new Uint8Array([4, 251, 255, 1]));
const OTHER = new Uint8Array([4, 9, 9, 9]).buffer;

let requests: string[];
let permission: NotificationPermission;
let current: ReturnType<typeof subscription> | null;
let made: number;
const real = { fetch: globalThis.fetch };

function subscription(key: ArrayBuffer | null) {
  return {
    options: { applicationServerKey: key },
    toJSON: () => ({ endpoint: `https://push.test/${made}`, keys: { p256dh: 'p', auth: 'a' } }),
    unsubscribe: async () => {
      current = null;
      return true;
    },
  };
}

const worker = {
  pushManager: {
    getSubscription: async () => current,
    subscribe: async ({ applicationServerKey }: { applicationServerKey: string }) => {
      assert.equal(applicationServerKey, KEY);
      made += 1;
      current = subscription(new Uint8Array([4, 251, 255, 1]).buffer);
      return current;
    },
  },
} as unknown as ServiceWorkerRegistration;

beforeEach(() => {
  requests = [];
  permission = 'granted';
  current = null;
  made = 0;
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    requests.push(`${init?.method ?? 'GET'} ${url}`);
    return Response.json({ ok: true });
  }) as typeof fetch;
  const Notification = {
    get permission() {
      return permission;
    },
    requestPermission: async () => permission,
  };
  Object.defineProperty(globalThis, 'Notification', { value: Notification, configurable: true });
  Object.defineProperty(globalThis.navigator, 'serviceWorker', {
    value: { register: async () => worker, ready: Promise.resolve(worker) },
    configurable: true,
  });
});

afterEach(() => {
  globalThis.fetch = real.fetch;
  Reflect.deleteProperty(globalThis, 'Notification');
  Reflect.deleteProperty(globalThis.navigator, 'serviceWorker');
});

test('turning it on tells the server where to send', async () => {
  assert.equal(await turnOn(worker, KEY), true);
  assert.deepEqual([made, requests], [1, ['PUT /api/push/subscription']]);
});

test('a refusal subscribes nothing', async () => {
  permission = 'denied';
  assert.equal(await turnOn(worker, KEY), false);
  assert.deepEqual([made, requests], [0, []]);
});

test('each visit renews what is there, or makes up for what was lost', async () => {
  await turnOn(worker, KEY);
  await keepOn(KEY);
  assert.equal(made, 1, 'the same subscription');
  current = null;
  await keepOn(KEY);
  assert.equal(made, 2, 'the phone had lost it');
  current = subscription(OTHER);
  await keepOn(KEY);
  assert.equal(made, 3, 'the server has another key now');
  assert.equal(requests.length, 4);
});

test('when the phone no longer allows it, the server hears so at once', async () => {
  await turnOn(worker, KEY);
  permission = 'denied';
  assert.equal(await keepOn(KEY), false);
  assert.equal(requests.at(-1), 'DELETE /api/push/subscription');
});
