import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import type { FamilyMember, MomentItem } from '../types';
import { albumShareSheet, momentShareSheet } from './shareSheet';

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

let sent: unknown;
function serverAnswers(status: number, body: object) {
  globalThis.fetch = (async (_url: string, init: RequestInit) => {
    sent = JSON.parse(String(init.body));
    return new Response(JSON.stringify(body), { status });
  }) as unknown as typeof fetch;
}
const created = {
  url: 'https://album.test/?share=t',
  expires_at: Date.UTC(2027, 0, 28, 9, 5) / 1000,
};
const member = {
  id: 'taro',
  shortName: 'たろう',
  albumLink: 'https://album.test/?album=taro',
} as FamilyMember;
const item = (id: string, type: 'photo' | 'video') =>
  ({ id, type, title: 'たろうと海', imageUrl: '', shareLink: `/?moment=${id}` }) as MomentItem;

test('the share sheet says what the link opens and until when', async () => {
  serverAnswers(200, created);
  const album = await albumShareSheet(member);
  assert.deepEqual(sent, { scope: 'album', target_ids: ['taro'] });
  assert.equal(album.link, created.url);
  assert.match(album.subtitle, /家族だけが、LINEでログインして1月28日 18:05まで見られます。これから追加する写真も/);
  assert.equal(album.message, 'アルバムを共有します（1月28日 18:05まで見られます）');

  const items = await momentShareSheet([item('a', 'photo'), item('b', 'video')]);
  assert.deepEqual(sent, { scope: 'bundle', target_ids: ['a', 'b'] });
  assert.equal(items.title, '写真1枚と動画1本を共有');
  assert.doesNotMatch(items.subtitle, /これから追加/);
  // What the other person gets with the link names nobody.
  assert.doesNotMatch(album.message + items.message, /太郎|たろう/);
});

test('without a link the share sheet says so and offers no other one', async () => {
  serverAnswers(500, { error: 'Internal server error' });
  for (const sheet of [await albumShareSheet(member), await momentShareSheet([item('a', 'photo')])]) {
    assert.equal(sheet.link, null);
    assert.match(sheet.subtitle, /共有リンクを作れませんでした/);
  }
});
