import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { DirectReaders } from '../api/client';
import { DirectReadingPanel } from './DirectReadingSection';

const show = (allowed_for: DirectReaders, ready = true, loaded = 0) =>
  renderToStaticMarkup(
    <DirectReadingPanel
      status={{ available: true, allowed_for, ready }}
      loaded={loaded}
      busy={false}
      error={null}
      onChange={() => undefined}
    />,
  );

test('there are three choices, and the one that counts is marked', () => {
  const html = show('owners');
  assert.equal(html.match(/<button/g)?.length, 3);
  assert.match(html, /aria-pressed="true"[^>]*>オーナーだけ/);
  assert.ok(!show('off').includes('role="status"'));
});

test('it says when files are left to encrypt, and that nobody has to do anything', () => {
  assert.ok(show('everyone', false).includes('すべて暗号化されると、自動で始まります'));
});

test('an owner can see that it works', () => {
  assert.ok(show('owners', true, 120 * 1024 ** 2).includes('120 MBを直接読み込みました'));
  assert.ok(show('owners').includes('1回目だけサーバーから'));
});
