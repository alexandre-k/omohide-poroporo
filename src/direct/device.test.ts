import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { afterEach, test } from 'node:test';
import vm from 'node:vm';
import {
  forget,
  fromDrive,
  fromServer,
  isFromDrive,
  noteTrouble,
  setUp,
  usesDrive,
  videoSource,
} from './device';

const real = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
const realStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
afterEach(() => {
  forget();
  for (const [name, was] of [['navigator', real], ['localStorage', realStorage]] as const) {
    if (was) Object.defineProperty(globalThis, name, was);
    else delete (globalThis as Record<string, unknown>)[name];
  }
});

function device(hasWorkers = true) {
  const seen = { registered: [] as string[], told: [] as unknown[] };
  const active = { postMessage: (message: unknown) => seen.told.push(message) };
  const serviceWorker = {
    addEventListener: () => undefined,
    startMessages: () => undefined,
    register: async (url: string) => void seen.registered.push(url),
    getRegistration: async () => ({ active }),
  };
  const value = hasWorkers ? { serviceWorker } : {};
  Object.defineProperty(globalThis, 'navigator', { value, configurable: true });
  const kept = new Map<string, string>();
  const localStorage = {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, text: string) => kept.set(key, text),
  };
  Object.defineProperty(globalThis, 'localStorage', { value: localStorage, configurable: true });
  return seen;
}

test('until the server allows it, addresses stay as they were', () => {
  const seen = device();
  setUp(false);
  assert.equal(fromDrive('/api/media/m-1'), '/api/media/m-1');
  assert.deepEqual(seen.registered, []);
});

test('addresses carry the mark, and lose it again', () => {
  const seen = device();
  setUp(true);
  assert.deepEqual(seen.registered, ['/sw.js']);
  for (const url of ['/api/media/m-1', '/api/media/m-1?download=1']) {
    const marked = fromDrive(url);
    assert.ok(isFromDrive(marked) && !isFromDrive(url));
    assert.equal(fromServer(marked), url);
  }
  assert.equal(fromDrive('/api/media/m-1?download=1'), '/api/media/m-1?download=1&direct=1');
});

test('a browser without service workers stays with the server', () => {
  device(false);
  setUp(true);
  assert.equal(usesDrive(), false);
  assert.equal(fromDrive('/api/media/m-1'), '/api/media/m-1');
});

test('a logout tells the worker to let go of everything', async () => {
  const seen = device();
  setUp(true);
  forget();
  await new Promise((done) => setTimeout(done, 1));
  assert.deepEqual(seen.told, ['forget']);
  assert.equal(usesDrive(), false);
});

test('videos stay with the server for a day after Drive gave trouble', () => {
  device();
  setUp(true);
  const url = fromDrive('/api/media/m-1');
  assert.equal(videoSource(url), url);
  noteTrouble();
  assert.equal(videoSource(url), '/api/media/m-1');
  localStorage.setItem('omohide.direct-video-trouble', String(Date.now() - 25 * 3600_000));
  assert.equal(videoSource(url), url);
});

test('the notifications work without the part that loads files', () => {
  const heard: string[] = [];
  const self = { addEventListener: (type: string) => heard.push(type) };
  const importScripts = () => {
    throw new Error('404');
  };
  vm.runInNewContext(readFileSync('public/sw.js', 'utf8'), { self, importScripts });
  assert.ok(heard.includes('push') && heard.includes('notificationclick'));
});
