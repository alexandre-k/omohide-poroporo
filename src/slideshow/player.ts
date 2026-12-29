import type { SlideshowItem } from './items';

/** Everything one item needs on the screen. Two of these take turns. */
export interface Deck {
  backdrop: HTMLCanvasElement;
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
  paused: boolean;
  /** The browser refused to play with sound. */
  muted: boolean;
  /** This device cannot play the video, so its picture stands in for it. */
  unplayable: boolean;
  /** Nothing has loaded yet, not even the preview. */
  waiting: boolean;
  /** Several in a row did not load at all: the show has stopped. */
  failed: boolean;
}

export interface PlayerOptions {
  clipLongVideos: boolean;
  /** TVs can only have one video open at a time. */
  loadVideosAhead: boolean;
  onChange: (view: PlayerView) => void;
}

export const PHOTO_SECONDS = 8;
export const STILL_SECONDS = 5;
export const CLIP_SECONDS = 60;
/** A video a little longer than the clip plays to its end. */
const CLIP_SLACK_SECONDS = 15;
const LOAD_AHEAD_SECONDS = 15;
export const STUCK_SECONDS = 25;
export const MAX_MISSES = 5;

type Loading = 'loading' | 'ready' | 'failed';

/** What has happened to the item in a deck so far. */
interface DeckState {
  index: number | null;
  still: Loading;
  photo: Loading;
  video: Loading;
}

const EMPTY: DeckState = { index: null, still: 'failed', photo: 'failed', video: 'failed' };

/**
 * Plays the items one after another, round and round. It works on the elements directly and gets
 * its time from `tick`, so React only draws the words and buttons on top.
 */
export class Player {
  private states: [DeckState, DeckState] = [{ ...EMPTY }, { ...EMPTY }];
  private active: 0 | 1 = 0;
  private index = 0;
  private shows: PlayerView['shows'] = 'still';
  private paused = false;
  private muted = false;
  private failed = false;
  private unplayable = false;
  private misses = 0;
  /** Seconds the current picture has been up, or that nothing has moved. */
  private held = 0;
  private stuck = 0;
  private lastTime = 0;
  private listeners: Array<[EventTarget, string, () => void]> = [];

  constructor(
    private decks: [Deck, Deck],
    private items: SlideshowItem[],
    private options: PlayerOptions,
  ) {
    decks.forEach((deck, i) => {
      const d = i as 0 | 1;
      this.listen(deck.still, 'load', () => {
        this.states[d].still = 'ready';
        paintBackdrop(deck.backdrop, deck.still);
        if (d === this.active) this.changed();
      });
      this.listen(deck.still, 'error', () => (this.states[d].still = 'failed'));
      this.listen(deck.photo, 'load', () => {
        this.states[d].photo = 'ready';
        if (this.states[d].still !== 'ready') paintBackdrop(deck.backdrop, deck.photo);
        if (d === this.active) this.showLoaded();
      });
      this.listen(deck.photo, 'error', () => (this.states[d].photo = 'failed'));
      this.listen(deck.video, 'playing', () => {
        // With a picture format it does not know, a browser may play the sound alone.
        this.states[d].video = deck.video.videoWidth > 0 ? 'ready' : 'failed';
        if (d === this.active) this.showLoaded();
      });
      this.listen(deck.video, 'error', () => {
        this.states[d].video = 'failed';
        if (d === this.active) this.showLoaded();
      });
      this.listen(deck.video, 'ended', () => {
        if (d === this.active) this.next();
      });
    });
  }

  /**
   * Call this straight from the tap on the start button. The tap lets these two video elements
   * play with sound from then on, whatever they are given to play; new elements would need a tap
   * each.
   */
  start(): void {
    for (const { video } of this.decks) {
      video.muted = false;
      video.load();
    }
    this.show(0);
  }

  next(): void {
    this.show((this.index + 1) % this.items.length);
  }

  previous(): void {
    this.show((this.index - 1 + this.items.length) % this.items.length);
  }

  togglePause(): void {
    this.paused = !this.paused;
    if (this.paused) this.video.pause();
    else if (this.isVideoOn()) this.play();
    this.changed();
  }

  /** Call this straight from a tap or a key. */
  unmute(): void {
    this.setMuted(false);
    if (this.isVideoOn() && !this.paused) this.play();
    this.changed();
  }

  retry(): void {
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
    if (this.paused || this.failed) return;
    if (this.isVideoOn()) this.tickVideo(seconds);
    else this.tickPicture(seconds);
  }

  private tickVideo(seconds: number): void {
    const { video } = this;
    if (video.currentTime !== this.lastTime) {
      this.lastTime = video.currentTime;
      this.stuck = 0;
    } else {
      this.stuck += seconds;
    }
    if (this.stuck >= STUCK_SECONDS) {
      if (this.shows === 'video') {
        this.next();
      } else {
        this.states[this.active].video = 'failed';
        this.showLoaded();
      }
      return;
    }
    // A phone call or another app can stop the video.
    if (video.paused && !video.ended && this.stuck >= 1) this.play();

    const length = Number.isFinite(video.duration) ? video.duration : Infinity;
    const clipped =
      this.options.clipLongVideos && length > CLIP_SECONDS + CLIP_SLACK_SECONDS;
    const end = clipped ? CLIP_SECONDS : length;
    if (video.currentTime >= end) this.next();
    else if (end - video.currentTime <= LOAD_AHEAD_SECONDS) this.prepareNext();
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
    this.held += seconds;
    if (this.held >= (isPhoto ? PHOTO_SECONDS : STILL_SECONDS)) this.next();
    else if (this.held >= 1) this.prepareNext();
  }

  private miss(): void {
    this.misses += 1;
    if (this.misses >= Math.min(MAX_MISSES, this.items.length)) {
      this.failed = true;
      this.changed();
    } else {
      this.next();
    }
  }

  private show(index: number): void {
    const again = index === this.index && this.states[this.active].index === index;
    this.video.pause();
    if (!again) {
      const other = this.active === 0 ? 1 : 0;
      if (this.states[this.active].index !== null) {
        if (!this.options.loadVideosAhead) this.unloadVideo(this.active);
        this.active = other;
      }
      if (this.states[this.active].index !== index) this.prepare(this.active, index);
    }
    this.index = index;
    this.shows = 'still';
    this.paused = false;
    this.unplayable = false;
    this.held = 0;
    this.stuck = 0;
    this.lastTime = 0;
    if (this.item.type === 'video') {
      if (again) {
        this.video.currentTime = 0;
      } else if (this.states[this.active].video === 'loading') {
        this.loadVideo(this.active);
      }
      if (this.isVideoOn()) this.play();
    }
    this.showLoaded();
  }

  /** Puts the best that has loaded on the screen. */
  private showLoaded(): void {
    const state = this.states[this.active];
    if (this.item.type === 'photo') {
      this.shows = state.photo === 'ready' ? 'photo' : 'still';
    } else if (state.video === 'failed') {
      this.shows = 'still';
      this.unplayable = true;
      this.stuck = 0;
      this.video.pause();
    } else if (state.video === 'ready') {
      this.shows = 'video';
      this.misses = 0;
    }
    this.changed();
  }

  private prepareNext(): void {
    const next = (this.index + 1) % this.items.length;
    const other = this.active === 0 ? 1 : 0;
    if (next !== this.index && this.states[other].index !== next) this.prepare(other, next);
  }

  private prepare(d: 0 | 1, index: number): void {
    this.unload(d);
    const item = this.items[index];
    const deck = this.decks[d];
    this.states[d] = {
      index,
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
    const { index } = this.states[d];
    if (index === null || video.hasAttribute('src')) return;
    video.preload = 'auto';
    video.muted = this.muted;
    video.setAttribute('src', this.items[index].mediaUrl);
    video.load();
  }

  /** Gives the memory back: a TV or an old tablet has little. */
  private unload(d: 0 | 1): void {
    const { still, photo, backdrop } = this.decks[d];
    this.states[d] = { ...EMPTY };
    still.removeAttribute('src');
    photo.removeAttribute('src');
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
    const { video, index } = this;
    video.play()?.catch((err: unknown) => {
      if (index !== this.index || this.paused) return;
      const name = err instanceof Error ? err.name : '';
      if (name === 'NotAllowedError' && !this.muted) {
        this.setMuted(true);
        this.play();
        this.changed();
      } else if (name === 'NotSupportedError' && this.states[this.active].video !== 'failed') {
        this.states[this.active].video = 'failed';
        this.showLoaded();
      }
    });
  }

  private setMuted(muted: boolean): void {
    this.muted = muted;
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
      paused: this.paused,
      muted: this.muted,
      unplayable: this.unplayable,
      waiting: this.shows === 'still' && !this.unplayable && this.states[this.active].still !== 'ready',
      failed: this.failed,
    });
  }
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
