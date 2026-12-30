import assert from 'node:assert/strict';
import { beforeEach, describe, test } from 'node:test';
import type { SlideshowItem } from './items';
import {
  MAX_MISSES,
  Player,
  STUCK_SECONDS,
  type Deck,
  type PlayerOptions,
  type PlayerView,
} from './player';

const PHOTO_SECONDS = 5;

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
  getAttribute(name: string) {
    return this.attributes.get(name) ?? null;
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

/** Holds the picture; the player notes on it how the picture fills it. */
class FakeMount {
  fit: string | undefined;
  style = {
    setProperty: (_name: string, value: string) => (this.fit = value),
    removeProperty: () => (this.fit = undefined),
  };
}

class FakeVideo extends FakeElement {
  paused = true;
  ended = false;
  muted = true;
  currentTime = 0;
  duration = NaN;
  videoWidth = 0;
  videoHeight = 1080;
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
  mount: FakeMount;
  still: FakeElement;
  photo: FakeElement;
  video: FakeVideo;
}

const fakeDeck = (): FakeDeck => ({
  backdrop: { width: 0, height: 0, getContext: () => null },
  mount: new FakeMount(),
  still: new FakeElement(),
  photo: new FakeElement(),
  video: new FakeVideo(),
});

const item = (id: string, type: 'photo' | 'video'): SlideshowItem => ({
  id,
  authorName: 'はなこ',
  authorAvatar: '',
  type,
  length: null,
  caption: '',
  day: '2026-05-05',
  time: '10:30',
  dayKnown: true,
  people: [],
  mediaUrl: id,
  lacksCopy: false,
  stillUrl: `${id}-still`,
});

let decks: [FakeDeck, FakeDeck];
let view: PlayerView;
let player: Player;

function begin(
  items: SlideshowItem[],
  options: Partial<PlayerOptions> = {},
  from?: { id: string; kept: boolean },
) {
  player = new Player(decks as unknown as [Deck, Deck], items, {
    photoSeconds: PHOTO_SECONDS,
    sound: true,
    loadVideosAhead: true,
    onChange: (next) => (view = next),
    ...options,
  });
  player.start(from);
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

  test('plays to its end, however long it is and however soon the photos change', () => {
    begin([item('a', 'video'), item('b', 'video')], { photoSeconds: 3 });
    on().video.begin(600);
    wait(599);
    assert.equal(view.item.id, 'a');
    assert.ok(player.progress() > 0.99);
    on().video.fire('ended');
    assert.equal(view.item.id, 'b');
  });

  test('can be stopped, and the show waits with it', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(20);
    wait(5);
    player.togglePaused();
    assertView({ paused: true, shows: 'video' });
    wait(STUCK_SECONDS * 3);
    assert.equal(view.item.id, 'a');
    assert.equal(on().video.paused, true);
    player.togglePaused();
    assertView({ paused: false });
    assert.equal(on().video.paused, false);
    player.togglePaused();
    player.go(1);
    assertView({ paused: false });
    assert.equal(on().video.paused, false);
  });

  test('stays silent when that was chosen, and asks for no touch', () => {
    for (const deck of decks) deck.video.refuse = (v) => (v.muted ? undefined : 'NotAllowedError');
    begin([item('a', 'video'), item('b', 'video')], { sound: false });
    assertView({ sound: false, soundRefused: false });
    assert.deepEqual(decks.map((d) => d.video.muted), [true, true]);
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
      wait(PHOTO_SECONDS + 1);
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
    assertView({ sound: false, soundRefused: true });
    assert.equal(on().video.paused, false);
    for (const deck of decks) deck.video.refuse = undefined;
    player.setSound(true);
    assertView({ sound: true, soundRefused: false });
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

describe('from Google Drive', () => {
  const direct = (id: string, type: 'photo' | 'video') => ({
    ...item(id, type),
    mediaUrl: `${id}?direct=1`,
  });

  test('a video that fails there plays from the server', () => {
    begin([direct('a', 'video'), item('b', 'video')]);
    assert.equal(on().video.src, 'a?direct=1');
    on().video.fire('error');
    assert.equal(on().video.src, 'a');
    assert.equal(on().video.paused, false);
    on().video.begin(20);
    assertView({ shows: 'video', unplayable: false });
  });

  test('so does one that never comes', () => {
    begin([direct('a', 'video'), item('b', 'video')]);
    wait(STUCK_SECONDS, false);
    assert.equal(on().video.src, 'a');
    assertView({ unplayable: false });
    wait(STUCK_SECONDS, false);
    assertView({ shows: 'still', unplayable: true });
  });

  test('a photo is tried from the server, too', () => {
    begin([direct('a', 'photo'), item('b', 'photo')]);
    on().photo.fire('error');
    assert.equal(on().photo.src, 'a');
    on().photo.fire('load');
    assertView({ shows: 'photo' });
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

  test('stay as long as somebody chose', () => {
    begin([item('a', 'photo'), item('b', 'photo')]);
    on().photo.fire('load');
    player.setPhotoSeconds(10);
    wait(9);
    assert.equal(view.item.id, 'a');
    assert.ok(player.progress() > 0.8);
    wait(1.5);
    assert.equal(view.item.id, 'b');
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
    player.recover();
    assertView({ failed: false, position });
    assert.equal(on().video.src, view.item.id);
  });

  test('begins again with another choice', () => {
    const [a, b, c] = [item('a', 'photo'), item('b', 'video'), item('c', 'photo')];
    begin([a, b, c]);
    player.go(1);
    player.switchTo([c, b]);
    assertView({ position: 1, total: 2 });
    assert.equal(view.item.id, 'c');
    // Only the current one is left: it begins again.
    player.switchTo([c]);
    assertView({ position: 1, total: 1 });
    assert.equal(on().photo.src, 'c');
  });

  test('goes back and forth', () => {
    begin([item('a', 'video'), item('b', 'photo'), item('c', 'video')]);
    on().video.begin(30);
    player.go(-1);
    assert.equal(view.item.id, 'c');
    player.go(1);
    player.go(1);
    assert.equal(view.item.id, 'b');
    assert.equal(decks.every((d) => d.video.paused), true);
  });

  test('keeps at most two items in memory and none afterwards', () => {
    const items = Array.from({ length: 6 }, (_, i) => item(`p${i}`, i % 2 ? 'video' : 'photo'));
    begin(items);
    for (let i = 0; i < 12; i++) {
      player.go(1);
      const held = decks.flatMap((d) => [d.photo.src, d.video.src]).filter(Boolean);
      assert.ok(held.length <= 2);
    }
    player.destroy();
    assert.equal(decks.flatMap((d) => [d.still.src, d.photo.src, d.video.src]).join(''), '');
  });
});

describe('staying on one', () => {
  test('a photo stays until somebody lets it go', () => {
    begin([item('a', 'photo'), item('b', 'photo')]);
    on().photo.fire('load');
    player.toggleKept();
    assertView({ kept: true });
    wait(PHOTO_SECONDS * 100);
    assert.equal(view.item.id, 'a');
    player.toggleKept();
    wait(PHOTO_SECONDS - 1);
    assert.equal(view.item.id, 'a');
    wait(2);
    assert.equal(view.item.id, 'b');
  });

  test('a video plays in full, over and over', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(600);
    player.toggleKept();
    wait(599);
    assert.equal(view.item.id, 'a');
    on().video.fire('ended');
    assert.equal(view.item.id, 'a');
    assert.equal(on().video.currentTime, 0);
    assert.equal(on().video.paused, false);
  });

  test('going to another one stays on that one', () => {
    begin([item('a', 'photo'), item('b', 'photo'), item('c', 'photo')]);
    player.toggleKept();
    player.go(1);
    on().photo.fire('load');
    wait(PHOTO_SECONDS * 10);
    assertView({ kept: true });
    assert.equal(view.item.id, 'b');
  });

  test('can begin that way, with the photo somebody had open', () => {
    begin([item('a', 'photo'), item('b', 'photo')], {}, { id: 'b', kept: true });
    assertView({ kept: true, position: 2 });
  });

  test('a video that freezes gets one more try, then its picture stays and nothing moves on', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().still.fire('load');
    on().video.begin(50);
    player.toggleKept();
    wait(5);
    wait(STUCK_SECONDS + 1, false);
    assertView({ shows: 'video' });
    assert.equal(on().video.currentTime, 0);
    wait(STUCK_SECONDS + 1, false);
    assertView({ shows: 'still', unplayable: true, kept: true });
    wait(PHOTO_SECONDS * 10);
    assert.equal(view.item.id, 'a');
    // The network is back.
    player.recover();
    on().video.begin(50);
    assertView({ shows: 'video', kept: true });
  });
});

describe('under a finger', () => {
  test('the neighbour gets ready on either side, and the show waits', () => {
    begin([item('a', 'photo'), item('b', 'photo'), item('c', 'photo')]);
    on().photo.fire('load');
    assert.notEqual(player.bringUp(1), view.deck);
    assert.equal(off().photo.src, 'b');
    player.bringUp(-1);
    assert.equal(off().photo.src, 'c');
    wait(PHOTO_SECONDS * 2);
    assert.equal(view.item.id, 'a');
    player.go(-1);
    assert.equal(view.item.id, 'c');
    assert.equal(on().photo.src, 'c');
  });

  test('a video that ends meanwhile goes on once the finger lets go', () => {
    begin([item('a', 'video'), item('b', 'video')]);
    on().video.begin(10);
    player.bringUp(-1);
    on().video.ended = true;
    on().video.fire('ended');
    assert.equal(view.item.id, 'a');
    player.letGo();
    assert.equal(view.item.id, 'b');
  });

  test('a single photo has no neighbour', () => {
    begin([item('a', 'photo')]);
    assert.equal(player.bringUp(1), null);
  });
});

describe('an album that changes meanwhile', () => {
  const [a, b, c] = [item('a', 'photo'), item('b', 'photo'), item('c', 'photo')];
  /** The server sends new objects each time. */
  const sent = (...items: SlideshowItem[]) => items.map((i) => ({ ...i }));

  test('goes on with the same picture, without loading it again', () => {
    begin([a, b]);
    on().photo.fire('load');
    const deck = view.deck;
    player.update(sent(c, a, b));
    assertView({ position: 2, total: 3, deck, shows: 'photo' });
    wait(2);
    assert.equal(off().photo.src, 'b');
    player.go(-1);
    assert.equal(view.item.id, 'c');
  });

  test('leaves a picture that was deleted', () => {
    begin([a, b, c]);
    player.go(1);
    player.update(sent(a, c));
    assert.equal(view.item.id, 'c');
    assert.equal(on().photo.src, 'c');
  });

  test('weeks of it leave no more than two items in memory', () => {
    let items = Array.from({ length: 30 }, (_, i) => item(`p${i}`, i % 3 ? 'video' : 'photo'));
    begin(items);
    for (let i = 0; i < 2000; i++) {
      wait(2);
      if (i % 50 === 0) {
        items = sent(...items, item(`new${i}`, 'video'));
        player.update(items);
      }
      player.go(i % 7 ? 1 : -1);
      const held = decks.flatMap((d) => [d.photo.src, d.video.src]).filter(Boolean);
      assert.ok(held.length <= 2);
    }
  });
});

test('a square cuts little off a photo, and nothing off a wide or an upright video', () => {
  begin([item('a', 'video'), item('b', 'photo')]);
  on().video.begin(20);
  assert.equal(on().mount.fit, 'contain');
  player.go(1);
  assert.equal(on().mount.fit, undefined);
  Object.assign(on().photo, { naturalWidth: 3024, naturalHeight: 4032 });
  on().photo.fire('load');
  assert.equal(on().mount.fit, 'cover');
});

test('hands over each photo once it has loaded, also the next one', () => {
  const loaded: string[] = [];
  const [first, second, film] = [item('a', 'photo'), item('b', 'photo'), item('c', 'video')];
  begin([first, second, film], {
    onPhoto: (it, picture) => loaded.push(`${it.id} ${(picture as unknown as FakeElement).src}`),
  });
  on().photo.fire('load');
  wait(1.5);
  off().photo.fire('load');
  assert.deepEqual(loaded, ['a a', 'b b']);
});
