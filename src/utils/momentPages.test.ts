import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { MomentItem } from '../types';
import {
  MomentPager,
  nearestDay,
  neighbour,
  type Direction,
  type MomentPage,
  type MomentQuery,
} from './momentPages';

const EVERYONE: MomentQuery = { people: [], order: 'captured' };
const SORA: MomentQuery = { people: ['sora'], order: 'captured' };

const post = (id: string) => ({ id }) as MomentItem;
const page = (ids: string, nextCursor: string | null, total?: number): MomentPage => ({
  moments: [...ids].map(post),
  nextCursor,
  total,
});

/** A server that answers when the test says so. */
function fakeServer() {
  const asked: Array<{ person?: string; cursor: string | null; direction: Direction }> = [];
  const answers: Array<{ ok: (page: MomentPage) => void; fail: () => void }> = [];
  const pager = new MomentPager((query, cursor, direction) => {
    asked.push({ person: query.people[0], cursor, direction });
    return new Promise((resolve, reject) => {
      answers.push({ ok: resolve, fail: () => reject(new Error('offline')) });
    });
  });
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  return {
    pager,
    asked,
    ids: () => pager.getState().moments.map((m) => m.id).join(''),
    answer: async (n: number, answer: MomentPage | 'fail') => {
      if (answer === 'fail') answers[n].fail();
      else answers[n].ok(answer);
      await settle();
    },
  };
}

test('scrolling adds the next part until everything is there', async () => {
  const { pager, asked, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  assert.equal(pager.getState().status, 'loading');
  await answer(0, page('abc', 'c1', 5));
  assert.deepEqual([ids(), pager.getState().hasMore, pager.getState().total], ['abc', true, 5]);

  pager.loadMore();
  pager.loadMore(); // Still on its way, so not asked for twice.
  await answer(1, page('de', null));
  assert.deepEqual([ids(), pager.getState().hasMore, pager.getState().total], ['abcde', false, 5]);

  pager.loadMore();
  assert.deepEqual(asked.map((a) => a.cursor), [null, 'c1']);
});

test('a post that arrives twice is listed once', async () => {
  const { pager, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  await answer(0, page('abc', 'c1', 4));
  pager.loadMore();
  await answer(1, page('cd', null));
  assert.equal(ids(), 'abcd');
});

test('a late answer for one person never shows up under another', async () => {
  const { pager, asked, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  pager.show(SORA);
  await answer(1, page('s', null, 1));
  await answer(0, page('abc', 'c1', 9));
  assert.deepEqual([ids(), pager.getState().total], ['s', 1]);
  assert.deepEqual(asked.map((a) => a.person), [undefined, 'sora']);
});

test('coming back to the same list keeps what was loaded', async () => {
  const { pager, asked, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  await answer(0, page('ab', null, 2));
  pager.show({ ...EVERYONE });
  assert.deepEqual([asked.length, ids()], [1, 'ab']);
});

test('a new post waits for the next visit, so nobody loses their place in the list', async () => {
  const { pager, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  await answer(0, page('ab', 'c1', 3));
  pager.markStale();
  pager.loadMore();
  await answer(1, page('c', null));
  assert.equal(ids(), 'abc');

  pager.show(EVERYONE);
  assert.equal(ids(), '');
  await answer(2, page('nabc', null, 4));
  assert.equal(ids(), 'nabc');
});

test('signing out leaves nothing behind for the next person', async () => {
  const { pager, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  pager.reset();
  await answer(0, page('ab', null, 2));
  assert.equal(ids(), '');
  pager.show(EVERYONE);
  await answer(1, page('x', null, 1));
  assert.equal(ids(), 'x');
});

test('after a lost connection the next try goes on from the same place', async () => {
  const { pager, asked, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  await answer(0, page('ab', 'c1', 3));
  pager.loadMore();
  await answer(1, 'fail');
  assert.deepEqual([ids(), pager.getState().status, pager.getState().hasMore], ['ab', 'failed', true]);
  pager.loadMore();
  await answer(2, page('c', null));
  assert.deepEqual([ids(), pager.getState().status], ['abc', 'ready']);
  assert.deepEqual(asked.map((a) => a.cursor), [null, 'c1', 'c1']);
});

test('listeners hear about every change until they leave', async () => {
  const { pager, answer } = fakeServer();
  const seen: string[] = [];
  const leave = pager.subscribe(() => seen.push(pager.getState().status));
  pager.show(EVERYONE);
  await answer(0, page('a', null, 1));
  pager.show(SORA);
  leave();
  await answer(1, page('s', null, 1));
  assert.deepEqual(seen, ['ready', 'loading']);
});

test('a list that is already complete asks the server for nothing', () => {
  const pager = MomentPager.holding([...'ab'].map(post));
  pager.loadMore();
  const { hasMore, status, total } = pager.getState();
  assert.deepEqual([hasMore, status, total], [false, 'ready', 2]);
  assert.equal(neighbour(pager.getState(), 'b', 1)?.id, 'a');
});

test('the full-screen view goes round only once every photo is loaded', () => {
  const moments = [...'abc'].map(post);
  const id = (m: MomentItem | null) => m?.id;
  const partly = {
    moments,
    total: 9,
    hasMore: true,
    status: 'ready',
    newer: 0,
    newerStatus: 'ready',
  } as const;
  assert.equal(id(neighbour(partly, 'a', 1)), 'b');
  assert.equal(neighbour(partly, 'c', 1), null);
  assert.equal(neighbour(partly, 'a', -1), null);

  const complete = { ...partly, total: 3, hasMore: false };
  assert.equal(id(neighbour(complete, 'c', 1)), 'a');
  assert.equal(id(neighbour(complete, 'a', -1)), 'c');
  assert.equal(neighbour({ ...complete, newer: 2 }, 'c', 1), null);
  assert.equal(neighbour(complete, 'not loaded', 1), null);
  assert.equal(neighbour({ ...complete, moments: [post('a')] }, 'a', 1), null);
});

test('from a day in the middle, newer posts are put on top and older ones below', async () => {
  const { pager, asked, ids, answer } = fakeServer();
  pager.show({ ...EVERYONE, before: 100 });
  await answer(0, { ...page('ef', 'down', 9), newer: 4, newerCursor: 'up' });
  assert.deepEqual([ids(), pager.getState().newer], ['ef', 4]);

  pager.loadNewer();
  pager.loadNewer();
  pager.loadMore();
  await answer(2, page('g', null));
  await answer(1, { ...page('cd', null), newerCursor: 'up2' });
  assert.deepEqual([ids(), pager.getState().newer], ['cdefg', 2]);
  assert.deepEqual(
    asked.map((a) => [a.cursor, a.direction]),
    [
      [null, 'older'],
      ['up', 'newer'],
      ['down', 'older'],
    ],
  );

  pager.loadNewer();
  await answer(3, 'fail');
  assert.deepEqual([pager.getState().newerStatus, pager.getState().status], ['failed', 'ready']);
  pager.loadNewer();
  // Someone deleted one of the two meanwhile: the end is where the server says it is.
  await answer(4, { ...page('b', null), newerCursor: null });
  assert.deepEqual([ids(), pager.getState().newer], ['bcdefg', 0]);
  pager.loadNewer();
  assert.equal(asked.length, 5);
});

/** An album with one post at each of these times. */
function albumOf(...times: Date[]) {
  const sorted = times.map((t) => t.getTime()).sort((a, b) => b - a);
  const item = (capturedAt: number) => ({ id: String(capturedAt), capturedAt }) as MomentItem;
  return async (query: MomentQuery, cursor: string | null, direction: Direction) => {
    const from = cursor === null ? query.before! * 1000 : Number(cursor);
    if (direction === 'newer') {
      return { moments: sorted.filter((t) => t > from).map(item), nextCursor: null };
    }
    const older = sorted.filter((t) => t < from);
    const newer = sorted.length - older.length;
    const newerCursor = newer > 0 ? String(older[0] ?? from - 1) : null;
    return { moments: older.map(item), nextCursor: null, newer, newerCursor };
  };
}

test('a day with photos is gone to as asked, one without leads to the nearest day', async () => {
  const album = albumOf(new Date(2015, 7, 3, 23, 59), new Date(2015, 7, 9, 0, 0));
  const goTo = async (...day: [number, number, number]) => {
    const found = await nearestDay(album, EVERYONE, new Date(...day));
    return found && `${found.getMonth() + 1}/${found.getDate()} ${found.getHours()}`;
  };
  assert.equal(await goTo(2015, 7, 3), '8/3 0');
  assert.equal(await goTo(2015, 7, 9), '8/9 0');
  assert.equal(await goTo(2015, 7, 5), '8/3 0');
  assert.equal(await goTo(2015, 7, 7), '8/9 0');
  assert.equal(await goTo(1999, 0, 1), '8/3 0');
  assert.equal(await goTo(2026, 0, 1), '8/9 0');
  assert.equal(await nearestDay(albumOf(), EVERYONE, new Date(2015, 0, 1)), null);
});

test('an edited post is replaced where it is, and a deleted one is gone from the count too', async () => {
  const { pager, ids, answer } = fakeServer();
  pager.show(EVERYONE);
  await answer(0, page('abc', 'c1', 9));
  pager.replace({ ...pager.getState().moments[1], caption: '海' });
  pager.replace(post('not loaded'));
  assert.deepEqual([ids(), pager.getState().moments[1].caption], ['abc', '海']);

  pager.remove('b');
  pager.remove('not loaded');
  assert.deepEqual([ids(), pager.getState().total], ['ac', 8]);
});

test('an edited date moves a post to its place, and out of sight when that part is not loaded', async () => {
  const at = (id: string, capturedAt: number, people = ['sora']) =>
    ({ id, capturedAt, createdAt: 1, people }) as MomentItem;
  const { pager, ids, answer } = fakeServer();
  pager.show(SORA);
  await answer(0, {
    moments: [at('a', 90), at('b', 80), at('c', 70)],
    nextCursor: 'c1',
    total: 9,
  });
  pager.replace(at('a', 75));
  assert.equal(ids(), 'bac');
  // It will come with a later part.
  pager.replace(at('a', 5));
  assert.deepEqual([ids(), pager.getState().total], ['bc', 9]);
  // Newer than a list that starts at some day: it is among those still to load on top.
  pager.show({ ...SORA, before: 95 });
  await answer(1, { moments: [at('b', 80), at('c', 70)], nextCursor: null, total: 9, newer: 3 });
  pager.replace(at('b', 99));
  assert.deepEqual([ids(), pager.getState().newer], ['c', 4]);
  pager.show(SORA);
  await answer(2, { moments: [at('b', 80), at('c', 70)], nextCursor: null, total: 9 });
  // Not a photo of this person any more.
  pager.replace(at('b', 80, ['taro']));
  assert.deepEqual([ids(), pager.getState().total], ['c', 8]);
});

test('reloading asks for the same list again', async () => {
  const { pager, ids, answer } = fakeServer();
  pager.reload();
  pager.show(EVERYONE);
  await answer(0, page('ab', null, 2));
  pager.reload();
  await answer(1, page('b', null, 1));
  assert.equal(ids(), 'b');
});
