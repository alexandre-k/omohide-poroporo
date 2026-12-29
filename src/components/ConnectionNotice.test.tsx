import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { UploadItem } from '../upload/queue';
import { sendProgress } from '../upload/labels';
import { WaitingForNetwork } from './ConnectionNotice';

test('it says what is wrong and that it goes on by itself', () => {
  const offline = renderToStaticMarkup(<WaitingForNetwork trouble="offline" />);
  assert.ok(offline.includes('インターネットにつながっていません'));
  const unreachable = renderToStaticMarkup(<WaitingForNetwork trouble="unreachable" />);
  // The phone may well be online, so it claims no more than it knows.
  assert.ok(!unreachable.includes('インターネット'));
  for (const html of [offline, unreachable]) assert.ok(html.includes('自動で続きを送ります'));
});

test('while it waits, how far it got stays and nothing claims to be sent', () => {
  const item = { status: 'sending', file: { size: 4_000_000 }, sentBytes: 1_000_000 } as UploadItem;
  const checking = { ...item, status: 'checking' } as UploadItem;
  assert.equal(sendProgress([item], true)?.label, '待っています… 0 / 1件（1.0 / 4.0 MB）');
  assert.equal(sendProgress([item], true)?.waiting, false);
  assert.equal(sendProgress([checking], true)?.label, '待っています…');
});
