import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import type { MomentItem } from '../types';
import { LatePreview } from './latePreview';

const moment = { id: 'm-1', mediaUrl: '/api/media/m-1', imageUrl: null } as MomentItem;
const picture = new Blob(['picture'], { type: 'image/jpeg' });
const at = (currentTime: number) => ({ currentTime }) as HTMLVideoElement;
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

let finishFile: (preview: Blob | null) => void;
let fileSignal: AbortSignal;
let onScreen: Blob | null;
let drawn: number;
let stored: string[];
let storeFails: boolean;
let made: MomentItem[];
let givenUp: number;

beforeEach(() => {
  onScreen = null;
  drawn = 0;
  stored = [];
  storeFails = false;
  made = [];
  givenUp = 0;
});

function open() {
  const late = new LatePreview(
    moment,
    {
      fromFile: (_url, signal) => {
        fileSignal = signal;
        return new Promise((resolve) => (finishFile = resolve));
      },
      fromScreen: async () => {
        drawn += 1;
        return onScreen;
      },
      store: async (id) => {
        if (storeFails) throw new Error('offline');
        stored.push(id);
        return { ...moment, imageUrl: '/preview' };
      },
    },
    (m) => made.push(m),
    () => (givenUp += 1),
  );
  void late.start();
  return late;
}

test('an opened video gets its preview without being played', async () => {
  open();
  finishFile(picture);
  await settled();
  assert.deepEqual(stored, ['m-1']);
  assert.equal(made[0].imageUrl, '/preview');
  assert.equal(givenUp, 0);
});

test('a phone that shows nothing by itself takes the preview from the video as it plays', async () => {
  const late = open();
  finishFile(null);
  await settled();
  assert.equal(givenUp, 1);

  await late.offer(at(0.1));
  assert.equal(drawn, 0);
  await late.offer(at(0.7));
  assert.deepEqual(stored, []);
  onScreen = picture;
  await late.offer(at(0.9));
  assert.equal(made.length, 1);
  await late.offer(at(1.1));
  assert.deepEqual(stored, ['m-1']);
});

test('the playing video can be faster, and then nothing is stored twice', async () => {
  const late = open();
  onScreen = picture;
  await late.offer(at(1));
  assert.ok(fileSignal.aborted);
  finishFile(picture);
  await settled();
  assert.deepEqual(stored, ['m-1']);
  assert.equal(givenUp, 0);
});

test('a video that never shows a picture is not tried for ever', async () => {
  const late = open();
  for (let second = 1; second < 60; second++) await late.offer(at(second));
  assert.ok(drawn < 10);
});

test('nothing says that a preview is being made once storing it failed', async () => {
  storeFails = true;
  open();
  finishFile(picture);
  await settled();
  assert.equal(givenUp, 1);
  assert.equal(made.length, 0);
});

test('closing the video ends the work', async () => {
  const late = open();
  late.stop();
  assert.ok(fileSignal.aborted);
  finishFile(null);
  onScreen = picture;
  await late.offer(at(1));
  await settled();
  assert.deepEqual(stored, []);
  assert.equal(givenUp, 0);
});
