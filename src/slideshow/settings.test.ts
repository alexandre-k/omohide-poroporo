import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { keepSettings, readSettings } from './settings';

const kept = new Map<string, string>();
const before = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');

beforeEach(() => {
  kept.clear();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (key: string) => kept.get(key) ?? null,
      setItem: (key: string, value: string) => void kept.set(key, value),
    },
  });
});
afterEach(() => {
  if (before) Object.defineProperty(globalThis, 'localStorage', before);
  else Reflect.deleteProperty(globalThis, 'localStorage');
});

test('begins as in the design, and keeps what somebody changes', () => {
  assert.deepEqual(readSettings(), {
    style: 'wood',
    photoSeconds: 5,
    clock: true,
    sound: true,
    order: 'newest',
    person: null,
    year: null,
  });
  keepSettings({ style: 'linen', clock: false });
  keepSettings({ person: 'sora' });
  const { style, clock, person, photoSeconds } = readSettings();
  assert.deepEqual([style, clock, person, photoSeconds], ['linen', false, 'sora', 5]);
});

test('takes nothing that is not a choice', () => {
  kept.set('omohide.frame', JSON.stringify({ style: 'gold', photoSeconds: 0, order: 1, year: 2025 }));
  const { style, photoSeconds, order, year } = readSettings();
  assert.deepEqual([style, photoSeconds, order, year], ['wood', 5, 'newest', null]);
  for (const broken of ['null', '"x"', '{']) {
    kept.set('omohide.frame', broken);
    assert.equal(readSettings().style, 'wood');
  }
});

test('works without a place to keep anything', () => {
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    get: () => {
      throw new Error('private browsing');
    },
  });
  keepSettings({ style: 'linen' });
  assert.equal(readSettings().style, 'wood');
});
