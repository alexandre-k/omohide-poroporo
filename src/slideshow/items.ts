import { fromDrive } from '../direct/device';
import type { MediaType, MemberId } from '../types';
import { formatDuration } from '../utils/dates';

/** As `GET /api/slideshow` sends it. */
export interface SlideshowItemDto {
  id: string;
  author_name: string;
  author_avatar: string;
  type: MediaType;
  duration_sec: number | null;
  caption: string;
  /** The day and the time in Japan, `YYYY-MM-DD` and `HH:MM`. */
  day: string;
  time: string;
  day_known: boolean;
  people: MemberId[];
  has_thumb: boolean;
  has_screen: boolean;
}

export interface SlideshowItem {
  id: string;
  authorName: string;
  authorAvatar: string;
  type: MediaType;
  /** Like 0:24, for a video whose length is known. */
  length: string | null;
  caption: string;
  day: string;
  time: string;
  /** False when `day` is only good for sorting. */
  dayKnown: boolean;
  people: MemberId[];
  /** What the frame shows: a video, or the photo as large as this screen needs it. */
  mediaUrl: string;
  /** `mediaUrl` is an original, and there is no smaller copy of it. */
  lacksCopy: boolean;
  /** The small preview picture, when there is one. */
  stillUrl: string | null;
}

export interface Selection {
  person: MemberId | null;
  year: string | null;
}

export type Order = 'newest' | 'oldest' | 'mixed';

export function mapSlideshowItem(
  dto: SlideshowItemDto,
  apiUrl: (path: string) => string,
  /** This screen is larger than the copies. */
  fullSize = false,
): SlideshowItem {
  const mediaUrl = apiUrl(`/api/media/${dto.id}`);
  return {
    id: dto.id,
    authorName: dto.author_name,
    authorAvatar: dto.author_avatar,
    type: dto.type,
    length: (dto.type === 'video' && formatDuration(dto.duration_sec)) || null,
    caption: dto.caption.trim(),
    day: dto.day,
    time: dto.time,
    dayKnown: dto.day_known,
    people: dto.people,
    mediaUrl: dto.has_screen && !fullSize ? `${mediaUrl}?variant=screen` : fromDrive(mediaUrl),
    lacksCopy: dto.type === 'photo' && !dto.has_screen,
    stillUrl: dto.has_thumb ? `${mediaUrl}?variant=thumb` : null,
  };
}

const yearOf = (item: SlideshowItem) => item.day.slice(0, 4);

export function select(items: SlideshowItem[], { person, year }: Selection): SlideshowItem[] {
  return items.filter(
    (item) =>
      (person === null || item.people.includes(person)) &&
      (year === null || yearOf(item) === year),
  );
}

/** The choice, without a person or a year that has nothing to show, or no longer has. */
export function withItems(items: SlideshowItem[], { person, year }: Selection): Selection {
  const has = (selection: Selection) => select(items, selection).length > 0;
  const shown = has({ person, year: null }) ? person : null;
  return { person: shown, year: has({ person: shown, year }) ? year : null };
}

/** Newest first. */
export function yearsIn(items: SlideshowItem[]): string[] {
  return [...new Set(items.map(yearOf))].sort().reverse();
}

export function shuffled<T>(items: T[], random: () => number = Math.random): T[] {
  const result = [...items];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

/** The server sends the oldest first. */
export function inOrder(items: SlideshowItem[], order: Order): SlideshowItem[] {
  if (order === 'mixed') return shuffled(items);
  return order === 'newest' ? [...items].reverse() : items;
}

/**
 * The order of a running show, brought up to date: what was deleted goes, what was edited changes,
 * and what is new comes right after the current one, so that a photo just posted turns up soon.
 */
export function refreshed(
  order: SlideshowItem[],
  latest: SlideshowItem[],
  currentId: string,
): SlideshowItem[] {
  const known = new Set(order.map((item) => item.id));
  const byId = new Map(latest.map((item) => [item.id, item]));
  const added = latest.filter((item) => !known.has(item.id));
  return order.flatMap((item) => {
    const still = byId.get(item.id);
    return [...(still ? [still] : []), ...(item.id === currentId ? added : [])];
  });
}

const inJapan = new Intl.DateTimeFormat('en-CA', {
  timeZone: 'Asia/Tokyo',
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
});
const DAY_MS = 24 * 60 * 60 * 1000;

/**
 * When it was taken: 今日 14:14, 昨日 09:05, 8月4日 10:30 or, for another year, 2025年8月4日. Null when
 * nobody knows.
 */
export function takenLabel(
  { day, time, dayKnown }: Pick<SlideshowItem, 'day' | 'time' | 'dayKnown'>,
  now = new Date(),
): string | null {
  if (!dayKnown) return null;
  const today = inJapan.format(now);
  if (day === today) return `今日 ${time}`;
  if (day === inJapan.format(now.getTime() - DAY_MS)) return `昨日 ${time}`;
  const [year, month, date] = day.split('-').map(Number);
  return day.slice(0, 4) === today.slice(0, 4)
    ? `${month}月${date}日 ${time}`
    : `${year}年${month}月${date}日`;
}
