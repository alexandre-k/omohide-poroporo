import type { MediaType, MemberId, MomentItem } from '../types';

/** By the day a photo was taken, or by when it was added to the album. */
export type MomentOrder = 'captured' | 'posted';

export interface MomentQuery {
  /** Posts with any of these people; empty for everyone. */
  people: MemberId[];
  type?: MediaType;
  order: MomentOrder;
}

export interface MomentPage {
  moments: MomentItem[];
  /** Where the next page begins, or null on the last one. */
  nextCursor: string | null;
  /** How many posts match in all. Only the first page says. */
  total?: number;
}

export interface MomentPagesState {
  /** What is loaded so far. */
  moments: MomentItem[];
  total: number;
  hasMore: boolean;
  status: 'loading' | 'ready' | 'failed';
}

const NOTHING_YET: MomentPagesState = { moments: [], total: 0, hasMore: true, status: 'loading' };

/** A list of posts that the server hands over in parts, newest first. */
export class MomentPager {
  private state = NOTHING_YET;
  private query: MomentQuery | null = null;
  private cursor: string | null = null;
  private stale = false;
  /** Goes up whenever the list starts over, so that late answers for the old one are dropped. */
  private run = 0;
  private readonly listeners = new Set<() => void>();
  private readonly fetchPage: (query: MomentQuery, cursor: string | null) => Promise<MomentPage>;

  constructor(fetchPage: (query: MomentQuery, cursor: string | null) => Promise<MomentPage>) {
    this.fetchPage = fetchPage;
  }

  /** A list that is complete from the start. */
  static holding(moments: MomentItem[]): MomentPager {
    const pager = new MomentPager(() => Promise.reject(new Error('nothing more to fetch')));
    pager.state = { moments, total: moments.length, hasMore: false, status: 'ready' };
    return pager;
  }

  getState = () => this.state;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  /** Starts the list for `query`. Keeps the one already here when it is the same and not stale. */
  show(query: MomentQuery) {
    if (!this.stale && JSON.stringify(query) === JSON.stringify(this.query)) return;
    this.reset();
    this.query = query;
    void this.fetchNext(query);
  }

  /** Posts have changed. The next `show` starts over; until then nobody loses their place. */
  markStale() {
    this.stale = true;
  }

  reset() {
    this.run += 1;
    this.stale = false;
    this.query = null;
    this.cursor = null;
    if (this.state !== NOTHING_YET) this.set(NOTHING_YET);
  }

  /** Asks the server for the same list again, for changes too large to follow one by one. */
  reload() {
    const query = this.query;
    this.reset();
    if (query) this.show(query);
  }

  /** Puts an edited post in place of the old one, and where its date belongs. */
  replace(moment: MomentItem) {
    const old = this.state.moments.find((m) => m.id === moment.id);
    if (!old) return;
    const people = this.query?.people ?? [];
    if (people.length > 0 && !people.some((id) => moment.people.includes(id))) {
      this.remove(moment.id);
      return;
    }
    if (moment.capturedAt === old.capturedAt || this.query?.order !== 'captured') {
      const moments = this.state.moments.map((m) => (m === old ? moment : m));
      this.set({ ...this.state, moments });
      return;
    }
    const moments = this.state.moments.filter((m) => m !== old);
    const place = moments.findIndex((m) => m.capturedAt < moment.capturedAt);
    if (place >= 0) moments.splice(place, 0, moment);
    // Older than everything here: it comes with a later part, if there is one.
    else if (!this.state.hasMore) moments.push(moment);
    this.set({ ...this.state, moments });
  }

  remove(id: string) {
    const moments = this.state.moments.filter((m) => m.id !== id);
    if (moments.length === this.state.moments.length) return;
    this.set({ ...this.state, moments, total: this.state.total - 1 });
  }

  /** Fetches the next part. Also the way to try again after a failure. */
  loadMore = () => {
    if (!this.query || !this.state.hasMore || this.state.status === 'loading') return;
    this.set({ ...this.state, status: 'loading' });
    void this.fetchNext(this.query);
  };

  private async fetchNext(query: MomentQuery) {
    const run = this.run;
    try {
      const page = await this.fetchPage(query, this.cursor);
      if (run !== this.run) return;
      this.cursor = page.nextCursor;
      const known = new Set(this.state.moments.map((m) => m.id));
      this.set({
        moments: [...this.state.moments, ...page.moments.filter((m) => !known.has(m.id))],
        total: page.total ?? this.state.total,
        hasMore: page.nextCursor !== null,
        status: 'ready',
      });
    } catch {
      if (run === this.run) this.set({ ...this.state, status: 'failed' });
    }
  }

  private set(state: MomentPagesState) {
    this.state = state;
    for (const listener of this.listeners) listener();
  }
}

/**
 * The post `step` places on in the full-screen view. Goes round at the ends only when everything
 * is loaded. Null when there is no such post, or not yet.
 */
export function neighbour(
  { moments, hasMore }: MomentPagesState,
  id: string,
  step: 1 | -1,
): MomentItem | null {
  const from = moments.findIndex((m) => m.id === id);
  if (from < 0 || moments.length < 2) return null;
  const to = from + step;
  if (hasMore) return moments[to] ?? null;
  return moments[(to + moments.length) % moments.length];
}
