import type { MediaType, MemberId, MomentItem } from '../types';
import { nextDay, startOfDay } from './dates';

/** By the day a photo was taken, or by when it was added to the album. */
export type MomentOrder = 'captured' | 'posted';

export interface MomentQuery {
  /** Posts with any of these people; empty for everyone. */
  people: MemberId[];
  type?: MediaType;
  order: MomentOrder;
  /** Words in the caption or the comments, or names of the people in it. */
  text?: string;
  /** Starts with the posts before this second. Newer ones can still be loaded on top. */
  before?: number;
}

export type Direction = 'older' | 'newer';

/** Asks the server for one page. The posts in it are newest first, in either direction. */
export type FetchPage = (
  query: MomentQuery,
  cursor: string | null,
  direction: Direction,
) => Promise<MomentPage>;

export interface MomentPage {
  moments: MomentItem[];
  /** Where the next page begins, or null on the last one. */
  nextCursor: string | null;
  /** Where the page with newer posts begins, or null when there are none. */
  newerCursor?: string | null;
  /** How many posts match in all, and how many are newer than this page. On the first page only. */
  total?: number;
  newer?: number;
}

export interface MomentPagesState {
  /** What is loaded so far. */
  moments: MomentItem[];
  total: number;
  hasMore: boolean;
  status: 'loading' | 'ready' | 'failed';
  /** How many posts are newer than the first one here. */
  newer: number;
  newerStatus: 'loading' | 'ready' | 'failed';
}

const NOTHING_YET: MomentPagesState = {
  moments: [],
  total: 0,
  hasMore: true,
  status: 'loading',
  newer: 0,
  newerStatus: 'ready',
};

/** A list of posts that the server hands over in parts, newest first. */
export class MomentPager {
  private state = NOTHING_YET;
  private query: MomentQuery | null = null;
  private cursor: string | null = null;
  private newerCursor: string | null = null;
  private stale = false;
  /** Goes up whenever the list starts over, so that late answers for the old one are dropped. */
  private run = 0;
  private readonly listeners = new Set<() => void>();
  private readonly fetchPage: FetchPage;

  constructor(fetchPage: FetchPage) {
    this.fetchPage = fetchPage;
  }

  /** A list that is complete from the start. */
  static holding(moments: MomentItem[]): MomentPager {
    const pager = new MomentPager(() => Promise.reject(new Error('nothing more to fetch')));
    pager.state = {
      ...NOTHING_YET,
      moments,
      total: moments.length,
      hasMore: false,
      status: 'ready',
    };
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
    this.newerCursor = null;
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
    if (place === 0 && this.state.newer > 0) {
      // Among the newer ones that are not loaded yet.
      this.set({ ...this.state, moments, newer: this.state.newer + 1 });
      return;
    }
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
      const first = this.cursor === null;
      const page = await this.fetchPage(query, this.cursor, 'older');
      if (run !== this.run) return;
      this.cursor = page.nextCursor;
      if (first) this.newerCursor = page.newerCursor ?? null;
      this.set({
        ...this.state,
        moments: [...this.state.moments, ...this.unknown(page)],
        total: page.total ?? this.state.total,
        hasMore: page.nextCursor !== null,
        status: 'ready',
        newer: page.newer ?? this.state.newer,
      });
    } catch {
      if (run === this.run) this.set({ ...this.state, status: 'failed' });
    }
  }

  /** Puts the next newer part on top. */
  loadNewer = () => {
    if (!this.query || !this.newerCursor || this.state.newerStatus === 'loading') return;
    this.set({ ...this.state, newerStatus: 'loading' });
    void this.fetchNewer(this.query, this.newerCursor);
  };

  private async fetchNewer(query: MomentQuery, cursor: string) {
    const run = this.run;
    try {
      const page = await this.fetchPage(query, cursor, 'newer');
      if (run !== this.run) return;
      this.newerCursor = page.newerCursor ?? null;
      this.set({
        ...this.state,
        moments: [...this.unknown(page), ...this.state.moments],
        // Posts can come and go meanwhile, so the cursor decides whether any are left.
        newer: this.newerCursor ? Math.max(1, this.state.newer - page.moments.length) : 0,
        newerStatus: 'ready',
      });
    } catch {
      if (run === this.run) this.set({ ...this.state, newerStatus: 'failed' });
    }
  }

  private unknown(page: MomentPage): MomentItem[] {
    const known = new Set(this.state.moments.map((m) => m.id));
    return page.moments.filter((m) => !known.has(m.id));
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
  { moments, hasMore, newer }: MomentPagesState,
  id: string,
  step: 1 | -1,
): MomentItem | null {
  const from = moments.findIndex((m) => m.id === id);
  if (from < 0 || moments.length < 2) return null;
  const to = from + step;
  if (hasMore || newer > 0) return moments[to] ?? null;
  return moments[(to + moments.length) % moments.length];
}

/** `day` when it has posts that match, otherwise the closest day that does. Null without any. */
export async function nearestDay(
  fetchPage: FetchPage,
  query: MomentQuery,
  day: Date,
): Promise<Date | null> {
  const end = nextDay(day).getTime();
  const page = await fetchPage({ ...query, before: end / 1000 }, null, 'older');
  const earlier = page.moments.at(0)?.capturedAt;
  if (earlier !== undefined && earlier >= day.getTime()) return day;
  const later = page.newerCursor
    ? (await fetchPage(query, page.newerCursor, 'newer')).moments.at(-1)?.capturedAt
    : undefined;
  if (earlier === undefined && later === undefined) return null;
  const earlierIsCloser =
    later === undefined || (earlier !== undefined && day.getTime() - earlier <= later - end);
  return startOfDay(earlierIsCloser ? earlier! : later!);
}
