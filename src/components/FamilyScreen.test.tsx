import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { personRemoval, personRestoration } from '../deletion';
import type { People, Person } from '../types';
import { FamilyList } from './FamilyScreen';
import { NameFields } from './NameFields';

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

const person = (shortName: string, more: Partial<Person> = {}): Person => ({
  id: shortName,
  shortName,
  fullName: '',
  reading: '',
  role: 'member',
  avatar: '',
  joined: true,
  leavesTraces: true,
  shareLinks: 0,
  ...more,
});

const show = (people: People | null, failed = false) =>
  renderToStaticMarkup(
    <FamilyList
      people={people}
      failed={failed}
      myId="はなこ"
      onBack={() => {}}
      onAdd={() => {}}
      onEdit={() => {}}
      onRestore={() => {}}
    />,
  );

test('the list says who has not joined yet, and how they do', () => {
  const html = show({
    members: [
      person('はなこ', { role: 'owner' }),
      person('うめ', { joined: false }),
      person('そら', { role: 'album', joined: false }),
    ],
    removed: [],
  });
  assert.ok(html.includes('オーナー · あなた'));
  assert.equal(html.match(/まだ参加していません/g)?.length, 1);
  assert.ok(html.includes('うめに参加してもらうには'));
  assert.ok(!html.includes('家族から外した人'));
});

test('it asks for the reading of names that have none, and only of those', () => {
  const html = show({
    members: [person('はなこ'), person('太郎', { reading: 'たろう' }), person('梅'), person('Sora')],
    removed: [person('次郎')],
  });
  assert.ok(html.includes('梅・Soraは、読み方がわからないので最後に並んでいます'));
  const done = show({ members: [person('太郎', { reading: 'たろう' })], removed: [] });
  assert.ok(!done.includes('あいうえお順に並べるには'));
});

test('the form asks for a reading only when the name needs one', () => {
  const form = (shortName: string) =>
    renderToStaticMarkup(
      <NameFields value={{ shortName, fullName: '', reading: '' }} onChange={() => {}} />,
    );
  assert.ok(form('花子').includes('よみがな'));
  assert.ok(!form('はなこ').includes('よみがな'));
  assert.ok(!form('').includes('よみがな'));
});

test('whoever was removed can be put back', () => {
  const html = show({ members: [person('はなこ')], removed: [person('たろう')] });
  assert.ok(html.includes('たろうを家族に戻す'));
  assert.ok(!html.includes('参加してもらうには'));
  assert.ok(show(null, true).includes('読み込めませんでした'));
});

test('before removing, it says what ends and that no photo goes', () => {
  const joined = personRemoval(person('たろう', { shareLinks: 2 }), () => {}).details.join();
  assert.match(joined, /すぐにログアウト/);
  assert.match(joined, /1件も消えません/);
  assert.match(joined, /合わせて2件/);
  assert.match(joined, /あとから戻せます/);

  const child = personRemoval(person('そら', { role: 'album', joined: false }), () => {});
  assert.doesNotMatch(child.details.join(), /ログアウト|投稿した|共有リンクと/);

  const mistake = { joined: false, leavesTraces: false };
  const gone = personRemoval(person('うめ', mistake), () => {}).details.join();
  assert.match(gone, /名前は残りません/);
  assert.doesNotMatch(gone, /戻せます/);

  const back = personRestoration(person('そら', { role: 'album' }), () => {});
  assert.doesNotMatch(back.details.join(), /ログイン/);
});

test('nothing is asked of the server before the answer, and its words reach the person', async () => {
  const asked: string[] = [];
  let answer = Response.json({ error: '自分を外すことはできません。' }, { status: 400 });
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    asked.push(`${init?.method} ${url}`);
    return answer;
  }) as typeof fetch;
  const seen: People[] = [];
  const request = personRemoval(person('taro'), (people) => seen.push(people));
  assert.deepEqual(asked, []);
  await assert.rejects(request.run(), /自分を外すことはできません/);
  answer = Response.json({ members: [], removed: [] });
  await request.run();
  assert.deepEqual(asked, ['DELETE /api/family/people/taro', 'DELETE /api/family/people/taro']);
  assert.deepEqual(seen, [{ members: [], removed: [] }]);
});
