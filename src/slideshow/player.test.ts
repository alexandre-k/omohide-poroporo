import assert from 'node:assert/strict';
import { beforeEach, describe, test } from 'node:test';
import type { SlideshowItem } from './items';
import {
  CLIP_SECONDS,
  MAX_MISSES,
  PHOTO_SECONDS,
  Player,
  STILL_SECONDS,
  STUCK_SECONDS,
  type Deck,
  type PlayerOptions,
  type PlayerView,
} from './player';

/** Stands in for an <img> or a <video>: it records what it was told, and the test does the rest. */
class FakeElement extends EventTarget {
  attributes = new Map<string, string>();
  set src(value: string) {
    this.setAttribute('src', value);
  }
  get src(): string {
    return this.attributes.get('src') ?? '';
  }
  setAttribute(name: string, value: string) {
    this.attributes.set(name, value);
  }
  removeAttribute(name: string) {
    this.attributes.delete(name);
  }
  hasAttribute(name: string) {
    return this.attributes.has(name);
  }
  fire(type: string) {
    this.dispatchEvent(new Event(type));
  }
}

class FakeVideo extends FakeElement {
  paused = true;
  ended = false;
  muted = true;
  currentTime = 0;
  duration = NaN;
  videoWidth = 0;
  preload = '';
  loads = 0;
  refuse: ((video: FakeVideo) => string | undefined) | undefined;
  load() {
    this.loads += 1;
    this.paused = true;
    this.currentTime = 0;
    this.duration = NaN;
    this.videoWidth = 0;
  }
  pause() {
    this.paused = true;
  }
  play() {
    const name = this.refuse?.(this);
    if (name) return Promise.reject(Object.assign(new Error(name), { name }));
    this.paused = false;
    return Promise.resolve();
  }
  /** The browser has the first picture and starts. */
  begin(duration: number, videoWidth = 1920) {
    this.duration = duration;
    this.videoWidth = videoWidth;
    this.fire('playing');
  }
}

interface FakeDeck {
  backdrop: { width: number; height: number; getContext: () => null };
  still: FakeElement;
  photo: FakeElement;
  video: FakeVideo;
}

const fakeDeck = (): FakeDeck => ({
  backdrop: { width: 0, height: 0, getContext: () => null },
  still: new FakeElement(),
  photo: new FakeElement(),
  video: new FakeVideo(),
});

const item = (id: string, type: 'photo' | 'video'): SlideshowItem => ({
  id,
  type,
  caption: '',
  day: '2026-05-05',
  people: [],
  mediaUrl: id,
  stillUrl: `${id}-still`,
});

let decks: [FakeDeck, FakeDeck];
let view: PlayerView;
let player: Player;

function begin(items: SlideshowItem[], options: Partial<PlayerOptions> = {}) {
  player = new Player(decks as unknown as [Deck, Deck], items, {
    clipLongVideos: true,
    loadVideosAhead: true,
    onChange: (next) => (view = next),
    ...options,
  });
  player.start();
}

const on = () => decks[view.deck];
const off = () => decks[view.deck === 0 ? 1 : 0];
/** Lets time pass; a video that plays moves on with it. */
function wait(seconds: number, moving = true) {
  for (let t = 0; t < seconds; t += 0.5) {
    const { video } = on();
    if (moving && !video.paused && video.videoWidth > 0) video.currentTime += 0.5;
    player.tick(0.5);
  }
}

function assertView(expected: Partial<PlayerView>) {
  assert.deepEqual({ ...view, ...expected }, view);
}

beforeEach(() => {
  decks = [fakeDeck(), fakeDeck()];
});

describe('videos', () => {
  test('one tap prepares both video elements for sound, and the first plays at once', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    assert.deepEqual(decks.map((d) => d.video.muted), [false, false]);
    assert.deepEqual(decks.map((d) => d.video.loads > 0), [true, true]);
    assert.equal(on().video.src, 'a');
    assert.equal(on().video.paused, false);
    assert.equal(view.shows, 'still');
    on().video.begin(20);
    assert.equal(view.shows, 'video');
  });

  test('until its picture or the video is there, the screen says that it is loading', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    assertView({ waiting: true });
    on().still.fire('load');
    assertView({ waiting: false, shows: 'still' });

    decks = [fakeDeck(), fakeDeck()];
    begin([{ ...item('a', 'video'), stillUrl: null }, item('b', 'video')]);
    assertView({ waiting: true });
    on().video.begin(20);
    assertView({ waiting: false, shows: 'video' });
  });

  test('the next one loads near the end, silently, and takes over when this one ends', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(40);
    wait(20);
    assert.equal(off().video.src, '');
    wait(8);
    assert.equal(off().video.src, 'b');
    assert.equal(off().video.paused, true);
    on().video.fire('ended');
    assert.equal(view.item.id, 'b');
    assert.equal(on().video.paused, false);
    assert.equal(off().video.paused, true);
  });

  test('a long video stops after a minute, or plays to its end when asked', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(600);
    wait(CLIP_SECONDS + 1);
    assert.equal(view.item.id, 'b');

    decks = [fakeDeck(), fakeDeck()];
    begin([item('a', 'video'), item('b', 'video')], { clipLongVideos: false });
    on().video.begin(600);
    wait(CLIP_SECONDS + 30);
    assert.equal(view.item.id, 'a');
  });

  test('a video just over a minute is not cut', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(CLIP_SECONDS + 10);
    wait(CLIP_SECONDS + 5);
    assert.equal(view.item.id, 'a');
  });

  test('a TV never has two videos open', () => {
    begin([item('a', 'video'), item('b', 'video')], { loadVideosAhead: false });
    on().video.begin(10);
    wait(8);
    assert.equal(off().still.src, 'b-still');
    assert.equal(off().video.src, '');
    on().video.fire('ended');
    assert.equal(on().video.src, 'b');
    assert.equal(off().video.src, '');
  });

  for (const [what, breakIt] of [
    ['a format it does not know', (v: FakeVideo) => v.fire('error')],
    ['sound without a picture', (v: FakeVideo) => v.begin(20, 0)],
    ['nothing for a long time', () => wait(STUCK_SECONDS)],
  ] as const) {
    test(`${what}: its picture stands in, then the show goes on`, () => {
      begin([item('a', 'video'), item('b', 'video')]);
      on().still.fire('load');
      breakIt(on().video);
      assertView({ shows: 'still', unplayable: true, failed: false });
      assert.equal(on().video.paused, true);
      wait(STILL_SECONDS + 1);
      assertView({ unplayable: false });
      assert.equal(view.item.id, 'b');
    });
  }

  test('a video that freezes halfway is left behind', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(50);
    wait(5);
    wait(STUCK_SECONDS + 1, false);
    assert.equal(view.item.id, 'b');
  });

  test('plays without sound when the browser insists, until someone asks for it', async () => {
    for (const deck of decks) {
      deck.video.refuse = (v) => (v.muted ? undefined : 'NotAllowedError');
    }
    begin([item('a', 'video'), item('b', 'video')]);
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(view.muted, true);
    assert.equal(on().video.paused, false);
    for (const deck of decks) deck.video.refuse = undefined;
    player.unmute();
    assert.equal(view.muted, false);
    assert.deepEqual(decks.map((d) => d.video.muted), [false, false]);
  });

  test('a single video starts over', () => {
    begin([item('a', 'video')]);
    on().video.begin(10);
    wait(9);
    on().video.fire('ended');
    assert.equal(on().video.currentTime, 0);
    assert.equal(on().video.paused, false);
    assert.equal(on().video.src, 'a');
  });
});

describe('photos', () => {
  test('stay for a while, then the show goes round', () => {
    begin([item('a', 'photo'), item('b', 'photo')]);
    on().photo.fire('load');
    assert.equal(view.shows, 'photo');
    wait(2);
    off().photo.fire('load');
    wait(PHOTO_SECONDS - 1);
    assert.equal(view.item.id, 'b');
    assert.equal(view.shows, 'photo');
    wait(PHOTO_SECONDS + 1);
    assert.equal(view.item.id, 'a');
  });

  test('one the browser cannot show, like HEIC, gives way to its preview', () => {
    begin([item('a', 'photo'), item('b', 'photo')]);
    on().still.fire('load');
    on().photo.fire('error');
    wait(PHOTO_SECONDS - 1);
    assertView({ shows: 'still', failed: false });
    assert.equal(view.item.id, 'a');
    wait(2);
    assert.equal(view.item.id, 'b');
  });
});

describe('the show', () => {
  test('stops when nothing loads any more, and can be tried again', () => {
    begin(Array.from({ length: 20 }, (_, i) => item(`v${i}`, 'video')));
    for (let i = 0; i < MAX_MISSES; i++) {
      assert.equal(view.failed, false);
      on().still.fire('error');
      on().video.fire('error');
      player.tick(0.5);
    }
    assert.equal(view.failed, true);
    const { position } = view;
    player.retry();
    assertView({ failed: false, position });
    assert.equal(on().video.src, view.item.id);
  });

  test('pauses, goes on, and jumps back and forth', () => {
    begin([item('a', 'video'), item('b', 'photo'), item('c', 'video')]);
    on().video.begin(30);
    player.togglePause();
    assert.equal(on().video.paused, true);
    wait(100);
    assert.equal(view.item.id, 'a');
    player.togglePause();
    assert.equal(on().video.paused, false);
    player.previous();
    assert.equal(view.item.id, 'c');
    player.next();
    player.next();
    assert.equal(view.item.id, 'b');
    assert.equal(decks.every((d) => d.video.paused), true);
  });

  test('keeps at most two items in memory and none afterwards', () => {
    const items = Array.from({ length: 6 }, (_, i) => item(`p${i}`, i % 2 ? 'video' : 'photo'));
    begin(items);
    for (let i = 0; i < 12; i++) {
      player.next();
      const held = decks.flatMap((d) => [d.photo.src, d.video.src]).filter(Boolean);
      assert.ok(held.length <= 2);
    }
    player.destroy();
    assert.equal(decks.flatMap((d) => [d.still.src, d.photo.src, d.video.src]).join(''), '');
  });
});
