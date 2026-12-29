import type { MediaType, MemberId } from '../types';

/** As `GET /api/slideshow` sends it. */
export interface SlideshowItemDto {
  id: string;
  type: MediaType;
  duration_sec: number | null;
  caption: string;
  /** The day in Japan, `YYYY-MM-DD`. */
  day: string;
  day_known: boolean;
  people: MemberId[];
  has_thumb: boolean;
}

export interface SlideshowItem {
  id: string;
  type: MediaType;
  caption: string;
  day: string;
  /** False when `day` is only good for sorting. */
  dayKnown: boolean;
  people: MemberId[];
  mediaUrl: string;
  /** The small preview picture, when there is one. */
  stillUrl: string | null;
}

export interface Selection {
  person: MemberId | null;
  year: string | null;
}

export function mapSlideshowItem(
  dto: SlideshowItemDto,
  apiUrl: (path: string) => string,
): SlideshowItem {
  const mediaUrl = apiUrl(`/api/media/${dto.id}`);
  return {
    id: dto.id,
    type: dto.type,
    caption: dto.caption.trim(),
    day: dto.day,
    dayKnown: dto.day_known,
    people: dto.people,
    mediaUrl,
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

/** 2026-08-04 → 2026年8月4日 */
export function dayLabel(day: string): string {
  const [year, month, date] = day.split('-').map(Number);
  return `${year}年${month}月${date}日`;
}

/** 動画12本・写真3枚 */
export function countLabel(items: SlideshowItem[]): string {
  const videos = items.filter((item) => item.type === 'video').length;
  const photos = items.length - videos;
  return [videos > 0 && `動画${videos}本`, photos > 0 && `写真${photos}枚`]
    .filter(Boolean)
    .join('・');
}
