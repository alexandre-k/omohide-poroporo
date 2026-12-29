import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { AlbumWatch, LOOK_SECONDS, RETRY_SECONDS } from './albumWatch';

const LOGGED_OUT = new Error('401');

let answer: 'ok' | 'gone' | 'loggedOut';
let looks: number;
let said: string[];
let album: AlbumWatch;

beforeEach(() => {
  answer = 'ok';
  looks = 0;
  said = [];
  album = new AlbumWatch({
    load: async () => {
      looks += 1;
      if (answer === 'gone') throw new Error('no network');
      if (answer === 'loggedOut') throw LOGGED_OUT;
      return [];
    },
    isLoggedOut: (err) => err === LOGGED_OUT,
    onItems: (_items, back) => said.push(back ? 'items, back again' : 'items'),
    onLink: (link) => said.push(link),
  });
});

const settled = () => new Promise((resolve) => setTimeout(resolve));

test('looks for new photos every ten minutes', async () => {
  album.tick(LOOK_SECONDS - 1);
  assert.equal(looks, 0);
  album.tick(1);
  await settled();
  assert.deepEqual(said, ['items']);
  album.tick(LOOK_SECONDS - 1);
  assert.equal(looks, 1);
});

test('without a network it says so once, tries often, and says when it is back', async () => {
  answer = 'gone';
  await album.look();
  album.tick(RETRY_SECONDS);
  await settled();
  assert.equal(looks, 2);
  assert.deepEqual(said, ['offline']);
  answer = 'ok';
  album.tick(RETRY_SECONDS);
  await settled();
  assert.deepEqual(said, ['offline', 'ok', 'items, back again']);
});

test('tries often while nothing loads, although the album answers', async () => {
  album.tick(RETRY_SECONDS, true);
  await settled();
  assert.equal(looks, 1);
});

test('an ended login is no reason to keep asking', async () => {
  answer = 'loggedOut';
  await album.look();
  album.tick(LOOK_SECONDS * 5);
  await settled();
  assert.equal(looks, 1);
  assert.deepEqual(said, ['loggedOut']);
});

test('one video that does not play has it look, but not again and again', async () => {
  album.tick(RETRY_SECONDS);
  album.suspect();
  await settled();
  album.suspect();
  await settled();
  assert.equal(looks, 1);
});

test('a closed frame hears nothing more', async () => {
  const look = album.look();
  album.stop();
  await look;
  assert.deepEqual(said, []);
});
