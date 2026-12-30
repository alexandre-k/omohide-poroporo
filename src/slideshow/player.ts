import { fromServer, isFromDrive, noteTrouble, videoSource } from '../direct/device';
import type { SlideshowItem } from './items';

/** Everything one item needs on the screen. Two of these take turns. */
export interface Deck {
  backdrop: HTMLCanvasElement;
  /** Holds the three below. How they fill it is set here, going by the picture's shape. */
  mount: HTMLElement;
  still: HTMLImageElement;
  photo: HTMLImageElement;
  video: HTMLVideoElement;
}

export interface PlayerView {
  item: SlideshowItem;
  position: number;
  total: number;
  deck: 0 | 1;
  /** still: the preview picture, while the rest loads or instead of it. */
  shows: 'still' | 'photo' | 'video';
  /** Stays on this one until somebody lets it go. A video starts over at its end. */
  kept: boolean;
  /** Somebody stopped the video. */
  paused: boolean;
  sound: boolean;
  /** The browser plays no sound before somebody has touched the screen. */
  soundRefused: boolean;
  /** This device cannot play the video, so its picture stands in for it. */
  unplayable: boolean;
  /** Nothing has loaded yet, not even the preview. */
  waiting: boolean;
  /** Several in a row did not load at all: the show has stopped. */
  failed: boolean;
}

export interface PlayerOptions {
  photoSeconds: number;
  sound: boolean;
  /** TVs can only have one video open at a time. */
  loadVideosAhead: boolean;
  onChange: (view: PlayerView) => void;
  /** A photo has loaded. It may be the next one, which nobody sees yet. */
  onPhoto?: (item: SlideshowItem, picture: HTMLImageElement) => void;
}

/** 1: the next one, -1: the one before. */
export type Step = 1 | -1;

const LOAD_AHEAD_SECONDS = 15;
export const STUCK_SECONDS = 25;
export const MAX_MISSES = 5;

type Loading = 'loading' | 'ready' | 'failed';

/** What has happened to the item in a deck so far. */
interface DeckState {
  item: SlideshowItem | null;
  still: Loading;
  photo: Loading;
  video: Loading;
}

const EMPTY: DeckState = { item: null, still: 'failed', photo: 'failed', video: 'failed' };

/**
 * Plays the items one after another, round and round. It works on the elements directly and gets
 * its time from `tick`, so React only draws the words and buttons on top.
 */
export class Player {
  private states: [DeckState, DeckState] = [{ ...EMPTY }, { ...EMPTY }];
  private active: 0 | 1 = 0;
  private index = 0;
  private shows: PlayerView['shows'] = 'still';
  private kept = false;
  private paused = false;
  private sound: boolean;
  private soundRefused = false;
  private failed = false;
  private unplayable = false;
  private misses = 0;
  /** Seconds the current picture has been up, or that nothing has moved. */
  private held = 0;
  private stuck = 0;
  private lastTime = 0;
  /** A kept video that froze gets one more try before its picture stands in. */
  private nudged = false;
  /** A finger is moving the picture. */
  private pulled = false;
  private listeners: Array<[EventTarget, string, () => void]> = [];

  constructor(
    private decks: [Deck, Deck],
    private items: SlideshowItem[],
    private options: PlayerOptions,
  ) {
    this.sound = options.sound;
    decks.forEach((deck, i) => {
      const d = i as 0 | 1;
      this.listen(deck.still, 'load', () => {
        this.states[d].still = 'ready';
        paintBackdrop(deck.backdrop, deck.still);
        setFit(deck.mount, deck.still.naturalWidth, deck.still.naturalHeight);
        if (d === this.active) this.changed();
      });
      this.listen(deck.still, 'error', () => (this.states[d].still = 'failed'));
      this.listen(deck.photo, 'load', () => {
        this.states[d].photo = 'ready';
        if (this.states[d].still !== 'ready') paintBackdrop(deck.backdrop, deck.photo);
        setFit(deck.mount, deck.photo.naturalWidth, deck.photo.naturalHeight);
        if (d === this.active) this.showLoaded();
        const { item } = this.states[d];
        if (item) this.options.onPhoto?.(item, deck.photo);
      });
      this.listen(deck.photo, 'error', () => {
        const src = deck.photo.getAttribute('src') ?? '';
        if (isFromDrive(src)) deck.photo.src = fromServer(src);
        else this.states[d].photo = 'failed';
      });
      this.listen(deck.video, 'playing', () => {
        // With a picture format it does not know, a browser may play the sound alone.
        this.states[d].video = deck.video.videoWidth > 0 ? 'ready' : 'failed';
        setFit(deck.mount, deck.video.videoWidth, deck.video.videoHeight);
        this.compareWays(d);
        if (d === this.active) this.showLoaded();
      });
      this.listen(deck.video, 'error', () => {
        if (this.loadFromServer(d)) return;
        this.states[d].video = 'failed';
        if (d === this.active) this.showLoaded();
      });
      this.listen(deck.video, 'ended', () => {
        if (d === this.active && !this.pulled) this.ended();
      });
    });
  }

  /**
   * Called straight from a tap, it lets these two video elements play with sound from then on,
   * whatever they are given to play; new elements would need a tap each. Without a tap the
   * browser may refuse the sound until `setSound`.
   */
  start({ id, kept = false }: { id?: string; kept?: boolean } = {}): void {
    for (const { video } of this.decks) {
      video.muted = !this.sound;
      video.load();
    }
    this.kept = kept;
    this.show(Math.max(0, this.items.findIndex((item) => item.id === id)));
  }

  go(step: Step): void {
    this.show(this.beside(step));
  }

  /**
   * Has the one a finger is pulling in ready in the other deck, null when there is no other. The
   * show waits until `go` or `letGo`.
   */
  bringUp(step: Step): 0 | 1 | null {
    this.pulled = true;
    return this.prepareBeside(step);
  }

  /** The finger brought the picture back. */
  letGo(): void {
    this.pulled = false;
    if (this.isVideoOn() && this.video.ended) this.ended();
  }

  toggleKept(): void {
    this.kept = !this.kept;
    this.held = 0;
    if (!this.kept && this.paused) this.togglePaused();
    this.changed();
  }

  /** Stops the video where it is, or lets it go on. The show waits with it. */
  togglePaused(): void {
    if (!this.isVideoOn()) return;
    this.paused = !this.paused;
    this.stuck = 0;
    if (this.paused) this.video.pause();
    else this.play();
    this.changed();
  }

  /** For photos only: a video always plays to its end. */
  setPhotoSeconds(seconds: number): void {
    this.options.photoSeconds = seconds;
    this.held = 0;
  }

  /** How much of the video or of the photo's time is over, from 0 to 1. */
  progress(): number {
    if (this.isVideoOn()) {
      const { currentTime, duration } = this.video;
      return duration > 0 && Number.isFinite(duration) ? Math.min(1, currentTime / duration) : 0;
    }
    return this.kept ? 0 : Math.min(1, this.held / this.options.photoSeconds);
  }

  /** Call this straight from a tap or a key. */
  setSound(on: boolean): void {
    this.sound = on;
    this.soundRefused = false;
    this.mute(!on);
    // The other one needs the touch too, when the show began without one: see `start`.
    this.decks[this.active === 0 ? 1 : 0].video.load();
    if (this.isVideoOn() && !this.paused) this.play();
    this.changed();
  }

  /** Another choice of photos and videos, from the first of them. There is always at least one. */
  switchTo(items: SlideshowItem[]): void {
    this.items = items;
    this.misses = 0;
    this.show(0);
  }

  /** The album has changed. There is always at least one item. */
  update(items: SlideshowItem[]): void {
    const current = this.item;
    const at = items.findIndex((item) => item.id === current.id);
    this.items = items;
    // The decks go by the objects, and an edited item is a new one.
    for (const state of this.states) {
      const same = items.find((item) => item.id === state.item?.id);
      if (same) state.item = same;
    }
    if (at >= 0) {
      this.index = at;
      this.changed();
    } else {
      this.show(Math.min(this.index, items.length - 1));
    }
  }

  /** Tries what is on the screen again, after the network or the server was away. */
  recover(): void {
    const blurred = this.item.type === 'photo' && this.shows === 'still';
    if (!this.failed && !this.unplayable && !blurred && this.stuck === 0) return;
    this.failed = false;
    this.misses = 0;
    this.states = [{ ...EMPTY }, { ...EMPTY }];
    this.show(this.index);
  }

  destroy(): void {
    for (const [target, type, listener] of this.listeners) {
      target.removeEventListener(type, listener);
    }
    this.unload(0);
    this.unload(1);
  }

  tick(seconds: number): void {
    if (this.failed || this.pulled || this.paused) return;
    if (this.isVideoOn()) this.tickVideo(seconds);
    else this.tickPicture(seconds);
  }

  private tickVideo(seconds: number): void {
    const { video } = this;
    if (video.currentTime !== this.lastTime) {
      this.lastTime = video.currentTime;
      this.stuck = 0;
      this.nudged = false;
    } else {
      this.stuck += seconds;
    }
    if (this.stuck >= STUCK_SECONDS) {
      if (this.shows === 'video' && !this.kept) {
        this.go(1);
      } else if (this.shows === 'video' && !this.nudged) {
        this.nudged = true;
        this.stuck = 0;
        this.startOver();
      } else if (this.loadFromServer(this.active)) {
        this.stuck = 0;
      } else {
        this.states[this.active].video = 'failed';
        this.showLoaded();
      }
      return;
    }
    // A phone call or another app can stop the video.
    if (video.paused && !video.ended && this.stuck >= 1) this.play();

    const length = Number.isFinite(video.duration) ? video.duration : Infinity;
    if (!this.kept && video.currentTime >= length) this.go(1);
    else if (length - video.currentTime <= LOAD_AHEAD_SECONDS) this.prepareBeside(1);
  }

  private tickPicture(seconds: number): void {
    const state = this.states[this.active];
    const isPhoto = this.item.type === 'photo';
    const picture = isPhoto && state.photo !== 'failed' ? state.photo : state.still;
    if (picture === 'loading') {
      this.stuck += seconds;
      if (this.stuck < STUCK_SECONDS) return;
      if (isPhoto && state.photo === 'loading') {
        state.photo = 'failed';
        this.stuck = 0;
      } else {
        state.still = 'failed';
      }
      return;
    }
    if (picture === 'failed') {
      this.miss();
      return;
    }
    this.misses = 0;
    this.stuck = 0;
    this.held += seconds;
    if (!this.kept && this.held >= this.options.photoSeconds) this.go(1);
    else if (this.held >= 1) this.prepareBeside(1);
  }

  private miss(): void {
    this.misses += 1;
    if (this.kept || this.misses >= Math.min(MAX_MISSES, this.items.length)) {
      this.failed = true;
      this.changed();
    } else {
      this.go(1);
    }
  }

  private show(index: number): void {
    const item = this.items[index];
    const again = this.states[this.active].item === item;
    this.video.pause();
    if (!again) {
      const other = this.active === 0 ? 1 : 0;
      if (this.states[this.active].item !== null) {
        if (!this.options.loadVideosAhead) this.unloadVideo(this.active);
        this.active = other;
      }
      if (this.states[this.active].item !== item) this.prepare(this.active, index);
    }
    this.index = index;
    this.pulled = false;
    this.paused = false;
    this.shows = 'still';
    this.failed = false;
    this.unplayable = false;
    this.held = 0;
    this.stuck = 0;
    this.lastTime = 0;
    if (item.type === 'video') {
      if (again) {
        this.video.currentTime = 0;
      } else if (this.states[this.active].video === 'loading') {
        this.loadVideo(this.active);
      }
      if (this.isVideoOn()) this.play();
    }
    this.showLoaded();
  }

  private ended(): void {
    if (this.kept) this.startOver();
    else this.go(1);
  }

  private startOver(): void {
    this.video.currentTime = 0;
    this.lastTime = 0;
    this.paused = false;
    this.play();
  }

  /** Puts the best that has loaded on the screen. */
  private showLoaded(): void {
    const state = this.states[this.active];
    if (this.item.type === 'photo') {
      this.shows = state.photo === 'ready' ? 'photo' : 'still';
    } else if (state.video === 'failed') {
      this.shows = 'still';
      this.unplayable = true;
      this.paused = false;
      this.stuck = 0;
      this.video.pause();
    } else if (state.video === 'ready') {
      this.shows = 'video';
      this.misses = 0;
    }
    this.changed();
  }

  private beside(step: Step): number {
    return (this.index + step + this.items.length) % this.items.length;
  }

  private prepareBeside(step: Step): 0 | 1 | null {
    if (this.items.length < 2) return null;
    const other = this.active === 0 ? 1 : 0;
    const index = this.beside(step);
    if (this.states[other].item !== this.items[index]) this.prepare(other, index);
    return other;
  }

  private prepare(d: 0 | 1, index: number): void {
    this.unload(d);
    const item = this.items[index];
    const deck = this.decks[d];
    this.states[d] = {
      item,
      still: item.stillUrl ? 'loading' : 'failed',
      photo: item.type === 'photo' ? 'loading' : 'failed',
      video: item.type === 'video' ? 'loading' : 'failed',
    };
    if (item.stillUrl) deck.still.src = item.stillUrl;
    if (item.type === 'photo') deck.photo.src = item.mediaUrl;
    else if (this.options.loadVideosAhead) this.loadVideo(d);
  }

  private loadVideo(d: 0 | 1): void {
    const { video } = this.decks[d];
    const { item } = this.states[d];
    if (item === null || video.hasAttribute('src')) return;
    video.preload = 'auto';
    video.muted = !this.sound || this.soundRefused;
    video.setAttribute('src', videoSource(item.mediaUrl));
    video.load();
  }

  /** A video that did not come from Google Drive. False: it already came from the server. */
  private loadFromServer(d: 0 | 1): boolean {
    const { video } = this.decks[d];
    const src = video.getAttribute('src') ?? '';
    if (!isFromDrive(src)) return false;
    video.setAttribute('src', fromServer(src));
    video.load();
    if (d === this.active && this.isVideoOn() && !this.paused) this.play();
    return true;
  }

  /** Drive is not worth trying first when the same video then plays from the server. */
  private compareWays(d: 0 | 1): void {
    const url = this.states[d].item?.mediaUrl ?? '';
    const src = this.decks[d].video.getAttribute('src') ?? '';
    if (isFromDrive(url) && !isFromDrive(src) && this.states[d].video === 'ready') noteTrouble();
  }

  /** Gives the memory back: a TV or an old tablet has little. */
  private unload(d: 0 | 1): void {
    const { still, photo, backdrop, mount } = this.decks[d];
    this.states[d] = { ...EMPTY };
    still.removeAttribute('src');
    photo.removeAttribute('src');
    mount.style.removeProperty(FIT);
    backdrop.width = backdrop.height = 1;
    this.unloadVideo(d);
  }

  private unloadVideo(d: 0 | 1): void {
    const { video } = this.decks[d];
    if (!video.hasAttribute('src')) return;
    video.pause();
    video.removeAttribute('src');
    video.load();
  }

  private play(): void {
    const { video, item } = this;
    const src = video.getAttribute('src');
    video.play()?.catch((err: unknown) => {
      if (item !== this.item || video.getAttribute('src') !== src) return;
      const name = err instanceof Error ? err.name : '';
      if (name === 'NotAllowedError' && !video.muted) {
        this.soundRefused = true;
        this.mute(true);
        this.play();
        this.changed();
      } else if (name === 'NotSupportedError' && this.states[this.active].video !== 'failed') {
        this.states[this.active].video = 'failed';
        this.showLoaded();
      }
    });
  }

  private mute(muted: boolean): void {
    for (const { video } of this.decks) video.muted = muted;
  }

  private isVideoOn(): boolean {
    return this.item.type === 'video' && this.states[this.active].video !== 'failed';
  }

  private get item(): SlideshowItem {
    return this.items[this.index];
  }

  private get video(): HTMLVideoElement {
    return this.decks[this.active].video;
  }

  private listen(target: EventTarget, type: string, listener: () => void): void {
    target.addEventListener(type, listener);
    this.listeners.push([target, type, listener]);
  }

  private changed(): void {
    this.options.onChange({
      item: this.item,
      position: this.index + 1,
      total: this.items.length,
      deck: this.active,
      shows: this.shows,
      kept: this.kept,
      paused: this.paused,
      sound: this.sound && !this.soundRefused,
      soundRefused: this.soundRefused,
      unplayable: this.unplayable,
      waiting: this.shows === 'still' && !this.unplayable && this.states[this.active].still !== 'ready',
      failed: this.failed,
    });
  }
}

/** An object-fit, for the stylesheet. */
const FIT = '--ss-fit';
/** Up to 4:3, on its side or upright, a square takes little off a picture. */
const NEARLY_SQUARE = 1.4;

function setFit(mount: HTMLElement, width: number, height: number): void {
  if (width <= 0 || height <= 0) return;
  const fills = Math.max(width / height, height / width) <= NEARLY_SQUARE;
  mount.style.setProperty(FIT, fills ? 'cover' : 'contain');
}

/**
 * Fills the sides of an upright video with its own colors. A few pixels stretched over the screen
 * look blurred without a blur filter, which is slow on TVs.
 */
function paintBackdrop(canvas: HTMLCanvasElement, picture: HTMLImageElement): void {
  canvas.width = 16;
  canvas.height = 9;
  canvas.getContext('2d')?.drawImage(picture, 0, 0, 16, 9);
}
