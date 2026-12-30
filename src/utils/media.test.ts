import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import {
  createMediaThumbnail,
  createVideoPreview,
  drawFrame,
  drawScreenCopy,
  isBlank,
} from './media';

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
/** How bright what was drawn is, 0 to 255. */
let brightness: number;
const original = {
  document: globalThis.document,
  location: globalThis.location,
  createObjectURL: URL.createObjectURL,
  revokeObjectURL: URL.revokeObjectURL,
  setTimeout: globalThis.setTimeout,
};

beforeEach(() => {
  behave = () => undefined;
  onPlay = () => undefined;
  canDraw = true;
  brightness = 120;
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
              getImageData: () => ({
                data: new Uint8ClampedArray(16 * 16 * 4).map((_, i) => (i % 4 === 3 ? 255 : brightness)),
              }),
            }),
            toBlob: (done: (blob: Blob) => void, type: string) =>
              done(new Blob(['picture'], { type })),
          },
  } as unknown as Document;
  globalThis.location = new URL('https://album.test/') as unknown as Location;
  URL.createObjectURL = () => 'blob:video';
  URL.revokeObjectURL = () => undefined;
  // Nobody wants to wait for the real time limits.
  globalThis.setTimeout = ((run: () => void) =>
    original.setTimeout(run, 20)) as unknown as typeof setTimeout;
});

afterEach(() => {
  globalThis.document = original.document;
  globalThis.location = original.location;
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

test('a black frame is passed over for a later one', async () => {
  brightness = 0;
  behave = (v) => {
    v.duration = 5;
    v.readyState = 4;
    v.fire('loadedmetadata');
    v.fire('seeked');
  };
  onPlay = (v) => {
    v.fire('timeupdate');
    brightness = 90;
    v.fire('timeupdate');
  };
  assert.equal((await createMediaThumbnail(video())).blob?.type, 'image/webp');
});

test('a video that is black to the end goes without a preview', async () => {
  brightness = 3;
  behave = (v) => {
    v.duration = 5;
    v.readyState = 4;
    v.fire('loadedmetadata');
  };
  onPlay = (v) => {
    v.fire('timeupdate');
    v.fire('ended');
  };
  assert.deepEqual(await createMediaThumbnail(video()), { blob: null, durationSec: 5 });
});

test('a dark evening is not black', () => {
  brightness = 24;
  assert.equal(isBlank(new FakeVideo() as unknown as HTMLVideoElement), false);
  brightness = 6;
  assert.equal(isBlank(new FakeVideo() as unknown as HTMLVideoElement), true);
});

test('a video in the album gets a preview, unless it is closed first', async () => {
  behave = (v) => {
    v.duration = 5;
    v.readyState = 4;
    v.fire('loadedmetadata');
    v.fire('seeked');
  };
  const open = new AbortController();
  assert.equal((await createVideoPreview('/api/media/m-1', open.signal))?.type, 'image/webp');

  behave = () => open.abort();
  assert.equal(await createVideoPreview('/api/media/m-1', open.signal), null);
  behave = () => assert.fail('opened a video nobody looks at');
  assert.equal(await createVideoPreview('/api/media/m-1', open.signal), null);
});

test('a video on the screen gives its frame once it shows one', async () => {
  const onScreen = new FakeVideo();
  const frame = () => drawFrame(onScreen as unknown as HTMLVideoElement);
  assert.equal(await frame(), null);
  onScreen.readyState = 3;
  assert.equal((await frame())?.type, 'image/webp');
  brightness = 0;
  assert.equal(await frame(), null);
});

test('a photo gets a copy for the screen only when that is much smaller', async () => {
  const photo = (naturalWidth: number, naturalHeight: number) =>
    ({ naturalWidth, naturalHeight }) as HTMLImageElement;
  const canvases: Array<{ width: number; height: number }> = [];
  const { createElement } = document;
  document.createElement = ((tag: string) => {
    const canvas = createElement(tag) as HTMLCanvasElement;
    const { toBlob } = canvas;
    canvas.toBlob = (done, type) => {
      canvases.push({ width: canvas.width, height: canvas.height });
      toBlob.call(canvas, done, type);
    };
    return canvas;
  }) as typeof document.createElement;

  assert.ok(await drawScreenCopy(photo(3024, 4032)));
  assert.deepEqual(canvases, [{ width: 1536, height: 2048 }]);
  // What a chat app sent is small already.
  assert.equal(await drawScreenCopy(photo(1920, 1440)), null);
  // A phone that is short of memory draws black.
  brightness = 0;
  assert.equal(await drawScreenCopy(photo(3024, 4032)), null);
});
