import type { SlideshowItem } from './items';

/** How the album can be reached right now. */
export type Link = 'ok' | 'offline' | 'loggedOut';

export interface AlbumWatchOptions {
  load: () => Promise<SlideshowItem[]>;
  isLoggedOut: (err: unknown) => boolean;
  /** `back`: the album could not be reached the last time. */
  onItems: (items: SlideshowItem[], back: boolean) => void;
  onLink: (link: Link) => void;
}

/** How often a running frame looks for new photos, and for the network when it is gone. */
export const LOOK_SECONDS = 10 * 60;
export const RETRY_SECONDS = 20;

/**
 * Keeps a frame that runs for days up to date, and notices when the network or the login is gone.
 * The time comes from `tick`, like the player's.
 */
export class AlbumWatch {
  private link: Link = 'ok';
  private since = 0;
  private asking = false;
  private done = false;

  constructor(private readonly options: AlbumWatchOptions) {}

  /** `trouble`: nothing loads any more, whatever the last look said. */
  tick(seconds: number, trouble = false): void {
    this.since += seconds;
    // Only a new login helps, and that opens the page anew.
    if (this.link === 'loggedOut') return;
    if (this.since >= (this.link === 'ok' && !trouble ? LOOK_SECONDS : RETRY_SECONDS)) {
      void this.look();
    }
  }

  /** Something did not load. Was it the network? */
  suspect(): void {
    if (this.link === 'ok' && this.since >= RETRY_SECONDS) void this.look();
  }

  async look(): Promise<void> {
    if (this.asking || this.done) return;
    this.asking = true;
    this.since = 0;
    try {
      const items = await this.options.load();
      if (this.done) return;
      const back = this.link !== 'ok';
      this.become('ok');
      this.options.onItems(items, back);
    } catch (err) {
      if (!this.done) this.become(this.options.isLoggedOut(err) ? 'loggedOut' : 'offline');
    } finally {
      this.asking = false;
    }
  }

  stop(): void {
    this.done = true;
  }

  private become(link: Link): void {
    if (link === this.link) return;
    this.link = link;
    this.options.onLink(link);
  }
}
