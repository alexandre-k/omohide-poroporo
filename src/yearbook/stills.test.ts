import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import type { MomentItem } from '../types';
import { clearest, loadPictures, sharpness, stillTimes } from './stills';

// Just enough of a browser: a <video> that goes where it is told, and a <canvas> that remembers
// what was drawn on it.
class FakeVideo extends EventTarget {
  muted = false;
  playsInline = false;
  preload = '';
  readyState = 1;
  seeking = false;
  duration = 10;
  videoWidth = 3840;
  videoHeight = 2160;
  requestVideoFrameCallback = (done: () => void) => queueMicrotask(done);
  private at = 0;
  set src(_: string) {
    queueMicrotask(() => this.dispatchEvent(new Event(readable ? 'loadedmetadata' : 'error')));
  }
  get currentTime() {
    return this.at;
  }
  set currentTime(time: number) {
    this.at = time;
    this.seeking = true;
    queueMicrotask(() => {
      if (stuckAt.includes(time)) return this.dispatchEvent(new Event('error'));
      this.seeking = false;
      this.readyState = 2;
      this.dispatchEvent(new Event('seeked'));
    });
  }
  play = async () => undefined;
  pause() {}
  load() {
    closed++;
  }
  removeAttribute() {}
}

class FakeImage {
  naturalWidth = 640;
  naturalHeight = 360;
  onload: (() => void) | null = null;
  set src(url: string) {
    if (url) queueMicrotask(() => this.onload?.());
  }
}

let readable = true;
let stuckAt: number[] = [];
let closed = 0;
let drawnAt: number[] = [];
const saved = { document: globalThis.document, location: globalThis.location, Image: globalThis.Image };

beforeEach(() => {
  readable = true;
  stuckAt = [];
  closed = 0;
  drawnAt = [];
  const canvas = () => ({
    width: 0,
    height: 0,
    getContext: () => ({
      drawImage: (source: unknown) => {
        if (source instanceof FakeVideo) drawnAt.push(source.currentTime);
      },
      getImageData: (_x: number, _y: number, w: number, h: number) => ({
        data: new Uint8ClampedArray(4 * w * h),
      }),
    }),
  });
  Object.assign(globalThis, {
    document: { createElement: (tag: string) => (tag === 'video' ? new FakeVideo() : canvas()) },
    location: new URL('https://album.example.com/'),
    Image: FakeImage,
  });
});
afterEach(() => void Object.assign(globalThis, saved));

const video = {
  id: 'm-1',
  type: 'video',
  mediaUrl: '/api/media/m-1',
  imageUrl: '/api/media/m-1?variant=thumb',
} as MomentItem;
const signal = () => new AbortController().signal;

test('a video gives three stills from the original, no larger than print needs', async () => {
  const pictures = await loadPictures(video, undefined, signal());
  assert.deepEqual(drawnAt, stillTimes(10));
  assert.deepEqual([pictures.count, pictures.main, pictures.fromPreview], [3, 1, false]);
  assert.deepEqual(pictures.size, { w: 2200, h: 1238 });
  assert.equal(closed, 1);
});

test('the chosen scene is the large one', async () => {
  const pictures = await loadPictures(video, 9.1, signal());
  assert.equal(drawnAt[pictures.main], 9.1);
  assert.equal(pictures.count, 3);
});

test('one place that cannot be read does not spoil the others', async () => {
  stuckAt = [stillTimes(10)[1]];
  const pictures = await loadPictures(video, undefined, signal());
  assert.deepEqual([pictures.count, pictures.fromPreview], [2, false]);
});

test('a video this browser cannot play is shown by its preview', async () => {
  readable = false;
  const pictures = await loadPictures(video, undefined, signal());
  assert.deepEqual([pictures.count, pictures.isVideo, pictures.fromPreview], [1, true, true]);
  assert.deepEqual(pictures.size, { w: 640, h: 360 });
});

test('stopping ends it at once, without falling back', async () => {
  const stop = new AbortController();
  stop.abort();
  await assert.rejects(loadPictures(video, undefined, stop.signal), { name: 'AbortError' });
  assert.deepEqual(drawnAt, []);
});

test('a chosen scene replaces the nearest of the others', () => {
  assert.deepEqual(stillTimes(100), [12, 50, 85]);
  assert.deepEqual(stillTimes(100, 55), [12, 55, 85]);
  assert.deepEqual(stillTimes(100, 2), [2, 50, 85]);
  assert.deepEqual(stillTimes(Infinity), [0]);
});

test('sharp and well lit beats blurred, dark or washed out', () => {
  const picture = (low: number, high: number, stripe: number) =>
    Array.from({ length: 32 * 32 * 4 }, (_, i) =>
      Math.floor((Math.floor(i / 4) % 32) / stripe) % 2 ? high : low,
    );
  const score = (rgba: number[]) => sharpness(rgba, 32, 32);
  const sharp = score(picture(60, 180, 2));
  assert.ok(sharp > score(picture(110, 130, 2)));
  assert.ok(sharp > score(picture(0, 20, 2)));
  assert.ok(sharp > score(picture(235, 255, 2)));
  assert.equal(clearest([10, 10.5, 11]), 1);
  assert.equal(clearest([10, 5, 11]), 2);
  assert.equal(clearest([7]), 0);
});
