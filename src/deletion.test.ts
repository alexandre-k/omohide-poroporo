import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { albumDeletion, momentsDeletion, notificationDeletion } from './deletion';
import type { FamilyMember, MomentItem, NotificationItem } from './types';

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

/** Answers each request with the next status, and notes what was asked. */
function answer(...statuses: number[]): string[] {
  const asked: string[] = [];
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    asked.push(`${init?.method} ${url}`);
    return Response.json({ error: 'Moment not found' }, { status: statuses.shift() ?? 200 });
  }) as typeof fetch;
  return asked;
}

const moment = (id: string, type: 'photo' | 'video' = 'photo') => ({ id, type }) as MomentItem;
const sora = { id: 'sora', shortName: 'そら', fullName: '見本 そら' } as FamilyMember;

test('asking deletes nothing, and says what goes', () => {
  const asked = answer();
  const request = momentsDeletion(
    [moment('a'), moment('b'), moment('c', 'video')],
    1,
    ['はなこ', 'そら'],
    true,
    () => {},
  );
  assert.equal(request.title, '写真2枚と動画1本を削除しますか？');
  assert.match(request.details.join(), /はなこ・そらのアルバム/);
  assert.match(request.details.join(), /1件はほかの人の投稿/);
  assert.match(request.details.join(), /ゴミ箱に30日間/);
  assert.match(request.details.join(), /ハートとコメントも一緒に消えます/);
  assert.deepEqual(asked, []);
  // S3 has no trash.
  const onS3 = momentsDeletion([moment('a')], 0, [], false, () => {});
  assert.doesNotMatch(onS3.details.join(), /ゴミ箱/);
  assert.match(onS3.details.join(), /元に戻すことはできません/);
});

test('a photo someone else deleted first counts as deleted', async () => {
  const asked = answer(200, 404);
  const gone: string[] = [];
  await momentsDeletion([moment('a'), moment('b')], 0, [], true, (id) => gone.push(id)).run();
  assert.deepEqual(gone, ['a', 'b']);
  assert.deepEqual(asked, ['DELETE /api/moments/a', 'DELETE /api/moments/b']);
});

test('a failure half way says how many are left, in Japanese', async () => {
  answer(200, 500);
  const gone: string[] = [];
  const request = momentsDeletion([moment('a'), moment('b'), moment('c')], 0, [], true, (id) =>
    gone.push(id),
  );
  await assert.rejects(request.run(), /1件を削除しましたが、残りの2件/);
  assert.deepEqual(gone, ['a']);
  answer(403);
  await assert.rejects(request.run(), /投稿した本人か、オーナーだけ/);
});

test('an album says what stays, and a changed one is not deleted', async () => {
  const preview = { photos: 3, videos: 0, kept: 2, share_links: 1, version: 'v1' };
  const request = albumDeletion(sora, preview, true, async () => assert.fail('not deleted'));
  const text = request.details.join();
  assert.match(text, /そらだけが写っている写真3枚/);
  assert.match(text, /2件は消えません/);
  assert.match(text, /共有リンク1件/);
  const asked = answer(409);
  await assert.rejects(request.run(), /何も削除していません/);
  assert.deepEqual(asked, ['DELETE /api/albums/sora?version=v1']);

  const onlyShared = { photos: 0, videos: 0, kept: 2, share_links: 0, version: 'v2' };
  const nothingGoes = albumDeletion(sora, onlyShared, true, async () => {}).details.join();
  assert.doesNotMatch(nothingGoes, /ゴミ箱|共有リンク|だけが写っている/);
});

test('deleting news says whose list it leaves, and what stays', () => {
  const news = (kind: NotificationItem['kind']) =>
    notificationDeletion(
      { id: 'n', kind, targetLabel: 'そら', mediaLabel: '写真' } as NotificationItem,
      () => {},
    ).details.join();
  assert.match(news('added'), /家族全員のお知らせ一覧.*そらの写真は消えません/);
  assert.match(news('comment'), /あなたのお知らせ一覧.*コメントと写真は消えません/);
  assert.match(news('hearts'), /あなたのお知らせ一覧.*ハートと写真は消えません/);
});
