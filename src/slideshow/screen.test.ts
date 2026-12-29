import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isTv, remoteKey } from './screen';

test('knows the keys of a keyboard and of TV remotes', () => {
  assert.equal(remoteKey({ key: 'ArrowRight', keyCode: 39 }), 'right');
  assert.equal(remoteKey({ key: 'Enter', keyCode: 13 }), 'ok');
  assert.equal(remoteKey({ key: 'Unidentified', keyCode: 461 }), 'back');
  assert.equal(remoteKey({ key: 'XF86Back', keyCode: 10009 }), 'back');
  assert.equal(remoteKey({ key: 'a', keyCode: 65 }), undefined);
});

test('tells TVs from tablets and computers', () => {
  const tvs = [
    'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/108.0.5359.211 Safari/537.36 WebAppManager',
    'Mozilla/5.0 (SMART-TV; LINUX; Tizen 8.0) AppleWebKit/537.36 (KHTML, like Gecko) 108.0.5359.1/8.0 TV Safari/537.36',
    'Mozilla/5.0 (Linux; Android 11; AFTKA) AppleWebKit/537.36 (KHTML, like Gecko) Silk/120.3.1 like Chrome/120.0.6099.193 Safari/537.36',
  ];
  const others = [
    'Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
    'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15',
    'Mozilla/5.0 (Linux; Android 14; SM-X710) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
  ];
  assert.deepEqual(tvs.map(isTv), [true, true, true]);
  assert.deepEqual(others.map(isTv), [false, false, false]);
});
