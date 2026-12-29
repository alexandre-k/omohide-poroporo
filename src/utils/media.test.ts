import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { createMediaThumbnail } from './media';

// Just enough of a browser: a <video> whose events each test decides, and a <canvas> that
// writes a picture.
class FakeVideo extends EventTarget {
  muted = false;
  playsInline = false;
  preload = '';
  readyState = 0;
  duration = NaN;
  currentTime = 0;
  videoWidth = 1920;
  videoHeight = 1080;
  played = false;
  private url = '';
  get src() {
    return this.url;
  }
  set src(url: string) {
    this.url = url;
    queueMicrotask(() => behave(this));
  }
  play() {
    this.played = true;
    queueMicrotask(() => onPlay(this));
    return Promise.resolve();
  }
  pause() {}
  load() {}
  removeAttribute() {
    this.url = '';
  }
  // The handler properties (`video.onseeked = …`) work like in a browser.
  dispatchEvent(event: Event): boolean {
    const handler = (this as unknown as Record<string, unknown>)[`on${event.type}`];
    if (typeof handler === 'function') handler.call(this, event);
    return super.dispatchEvent(event);
  }
  fire(type: string) {
    this.dispatchEvent(new Event(type));
  }
}

let behave: (video: FakeVideo) => void;
let onPlay: (video: FakeVideo) => void;
let canDraw: boolean;
const original = {
  document: globalThis.document,
  createObjectURL: URL.createObjectURL,
  revokeObjectURL: URL.revokeObjectURL,
  setTimeout: globalThis.setTimeout,
};

beforeEach(() => {
  behave = () => undefined;
  onPlay = () => undefined;
  canDraw = true;
  globalThis.document = {
    createElement: (tag: string) =>
      tag === 'video'
        ? new FakeVideo()
        : {
            width: 0,
            height: 0,
            toDataURL: () => 'data:image/webp;base64,',
            getContext: () => ({
              drawImage: () => {
                if (!canDraw) throw new Error('no frame');
              },
            }),
            toBlob: (done: (blob: Blob) => void, type: string) =>
              done(new Blob(['picture'], { type })),
          },
  } as unknown as Document;
  URL.createObjectURL = () => 'blob:video';
  URL.revokeObjectURL = () => undefined;
  // Nobody wants to wait for the real time limits.
  globalThis.setTimeout = ((run: () => void) =>
    original.setTimeout(run, 20)) as unknown as typeof setTimeout;
});

afterEach(() => {
  globalThis.document = original.document;
  URL.createObjectURL = original.createObjectURL;
  URL.revokeObjectURL = original.revokeObjectURL;
  globalThis.setTimeout = original.setTimeout;
});

const video = () => new File(['bytes'], 'clip.mov', { type: 'video/quicktime' });

test('a video gets a preview when the browser loads no frame before it plays (iOS)', async () => {
  behave = (v) => {
    v.duration = 24.3;
    v.readyState = 1;
    v.fire('loadedmetadata');
  };
  onPlay = (v) => {
    v.readyState = 2;
    v.fire('timeupdate');
  };
  const made = await createMediaThumbnail(video());
  assert.equal(made.blob?.type, 'image/webp');
  assert.equal(made.durationSec, 24);
});

test('a video that never shows a frame still ends, with its length', async () => {
  behave = (v) => {
    v.duration = 61;
    v.readyState = 1;
    v.fire('loadedmetadata');
  };
  assert.deepEqual(await createMediaThumbnail(video()), { blob: null, durationSec: 61 });
});

test('a video that does not even load ends without a preview', async () => {
  assert.equal((await createMediaThumbnail(video())).blob, null);
  behave = (v) => v.fire('error');
  assert.equal((await createMediaThumbnail(video())).blob, null);
});

test('a frame that cannot be drawn ends without a preview', async () => {
  canDraw = false;
  behave = (v) => {
    v.duration = 5;
    v.readyState = 4;
    v.fire('loadedmetadata');
    v.fire('loadeddata');
    v.fire('seeked');
  };
  assert.deepEqual(await createMediaThumbnail(video()), { blob: null, durationSec: 5 });
});
