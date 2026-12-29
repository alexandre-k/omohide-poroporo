import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findPlace, isSavedOnApple, type BrowserFacts } from './place';

const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)';
const safari = (version: string) => `${IPHONE} Version/${version} Mobile/15E148 Safari/604.1`;

function facts(userAgent: string, more: Partial<BrowserFacts> = {}): BrowserFacts {
  return { userAgent, touchPoints: 5, standalone: false, canPush: false, ...more };
}

test('in Safari, the button that Apple names for each version', () => {
  assert.deepEqual(findPlace(facts(safari('27.1'))), { kind: 'save', via: 'page-menu' });
  assert.deepEqual(findPlace(facts(safari('26.4'))), { kind: 'save', via: 'more' });
  assert.deepEqual(findPlace(facts(safari('18.7'))), { kind: 'save', via: 'share-bottom' });
});

test('in LINE, on an iPhone and on Android', () => {
  assert.deepEqual(findPlace(facts(`${IPHONE} Mobile/15E148 Safari Line/15.20.0`)), { kind: 'line' });
  const android =
    'Mozilla/5.0 (Linux; Android 16; Pixel 9; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/140.0.0.0 Mobile Safari/537.36 Line/15.20.0/IAB';
  assert.deepEqual(findPlace(facts(android, { canPush: true })), { kind: 'line' });
});

test('in Chrome on an iPhone and in Safari on an iPad, the button is at the top', () => {
  const chrome = `${IPHONE} CriOS/140.0.0.0 Mobile/15E148 Safari/604.1`;
  assert.deepEqual(findPlace(facts(chrome)), { kind: 'save', via: 'share-top' });
  const ipad =
    'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Safari/605.1.15';
  assert.deepEqual(findPlace(facts(ipad)), { kind: 'save', via: 'share-top' });
  // The same words from a Mac, which notifies without any of this.
  assert.deepEqual(findPlace(facts(ipad, { touchPoints: 0, canPush: true })), { kind: 'here', onApple: false });
});

test('in the saved album, on Android and on a computer, right there', () => {
  const saved = facts(safari('27.1'), { standalone: true, canPush: true });
  assert.deepEqual(findPlace(saved), { kind: 'here', onApple: true });
  assert.equal(isSavedOnApple(saved), true);
  const android = facts(
    'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36',
    { canPush: true, standalone: true },
  );
  assert.deepEqual(findPlace(android), { kind: 'here', onApple: false });
  // Logging in with LINE works there, so it needs no number.
  assert.equal(isSavedOnApple(android), false);
});

test('nothing is offered where it cannot work', () => {
  const old = safari('16.3').replace('18_7', '16_3');
  assert.deepEqual(findPlace(facts(old)), { kind: 'none' });
  assert.deepEqual(findPlace(facts(old, { standalone: true })), { kind: 'none' });
  assert.equal(findPlace(facts(safari('16.4').replace('18_7', '16_4'))).kind, 'save');
  assert.deepEqual(findPlace(facts(`${IPHONE} Mobile/15E148 Instagram 300.0`)), { kind: 'none' });
});
