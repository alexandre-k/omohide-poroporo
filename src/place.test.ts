import assert from 'node:assert/strict';
import { test } from 'node:test';
import { rememberPlace, takePlace, type Place } from './place';
import { WHOLE_TIMELINE } from './utils/timelineView';

const kept = new Map<string, string>();
Object.defineProperty(globalThis, 'sessionStorage', {
  value: {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  },
  configurable: true,
});

const place: Place = {
  screen: 'albums',
  albumId: 'hanako',
  view: { ...WHOLE_TIMELINE, people: ['taro'], jump: { shown: new Date(2024, 7, 1) } },
  toast: { title: 'たろうが写真2枚を追加しました', subtitle: '' },
};

test('the album opens where it was, once', () => {
  rememberPlace(place);
  assert.deepEqual(takePlace(), place);
  assert.equal(takePlace(), null);
});

test('a message with a button does not come back, because the button would do nothing', () => {
  rememberPlace({ ...place, toast: { ...place.toast!, actionLabel: '見る', onAction: () => {} } });
  assert.equal(takePlace()?.toast, null);
});
