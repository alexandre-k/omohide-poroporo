import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Reactions } from '../types';
import { heartCount, heartLine, ReactionStore, type ReactionsApi } from './reactions';

const none: Reactions = { hearted: false, heartNames: [], comments: [] };

/** An API whose answers the test gives by hand. */
function manualApi() {
  const calls: Array<{ name: string; args: unknown[]; answer: (r: never) => void; fail: () => void }> =
    [];
  const record =
    (name: string) =>
    (...args: unknown[]) =>
      new Promise<never>((resolve, reject) => {
        calls.push({ name, args, answer: resolve, fail: () => reject(new Error('offline')) });
      });
  const api: ReactionsApi = {
    getReactions: record('get'),
    setHeart: record('heart'),
    addComment: record('add'),
    deleteComment: record('delete'),
  };
  return { api, calls };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 5));

async function loadedStore(reactions: Reactions) {
  const { api, calls } = manualApi();
  const store = new ReactionStore(api);
  store.load('m-1');
  await settle();
  calls.shift()?.answer({ 'm-1': reactions } as never);
  await settle();
  return { store, calls };
}

test('the person comes first and long lists are shortened', () => {
  assert.equal(heartLine(none), '');
  assert.equal(heartLine({ ...none, hearted: true, heartNames: ['はなこ'] }), 'あなた・はなこ');
  const many = { ...none, hearted: true, heartNames: ['はなこ', 'たろう', 'そら', 'じろう'] };
  assert.equal(heartLine(many), 'あなた・はなこ・たろう ほか2人');
  assert.equal(heartCount(many), 5);
  assert.equal(heartCount(undefined), 0);
});

test('photos that appear together are asked for together, 50 at a time', async () => {
  const { api, calls } = manualApi();
  const store = new ReactionStore(api);
  for (let i = 0; i < 60; i++) store.load(`m-${i}`);
  store.load('m-0');
  await settle();
  assert.deepEqual(calls.map((c) => (c.args[0] as string[]).length), [50, 10]);
});

test('a heart shows at once and goes back when saving fails', async () => {
  const { store, calls } = await loadedStore({ ...none, heartNames: ['はなこ'] });
  const tapped = store.toggleHeart('m-1');
  assert.equal(store.get('m-1')?.hearted, true);
  assert.deepEqual(calls[0].args, ['m-1', true]);
  calls[0].fail();
  await assert.rejects(tapped, /offline/);
  assert.deepEqual(store.get('m-1'), { ...none, heartNames: ['はなこ'] });
});

test('a list asked for before the heart does not take it away again', async () => {
  const { store, calls } = await loadedStore(none);
  store.refresh('m-1');
  await settle();
  const tapped = store.toggleHeart('m-1');
  calls[1].answer({ ...none, hearted: true } as never);
  await tapped;
  calls[0].answer({ 'm-1': none } as never);
  await settle();
  assert.equal(store.get('m-1')?.hearted, true);
});

test('two changes at once end with a fresh look at the server', async () => {
  const { store, calls } = await loadedStore(none);
  const tapped = store.toggleHeart('m-1');
  const sent = store.addComment('m-1', 'いいね');
  calls[1].answer(none as never);
  calls[0].answer({ ...none, hearted: true } as never);
  await Promise.all([tapped, sent]);
  await settle();
  assert.equal(calls[2].name, 'get');
});
