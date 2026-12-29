import type { MemberId, MomentItem } from '../types';

/** About thirty pages: a book people leaf through to the end. */
export const FIRST_CHOICE = 40;
/** What a phone can put together in one go. */
export const MOST_IN_A_BOOK = 150;

export const yearOf = (moment: MomentItem) => new Date(moment.capturedAt).getFullYear();
const monthOf = (moment: MomentItem) => new Date(moment.capturedAt).getMonth();
export const monthName = (moment: MomentItem) => `${monthOf(moment) + 1}月`;

/** What someone wrote, without the words the album puts in when nobody wrote anything. */
export function captionOf({ caption }: MomentItem): string {
  const text = caption.trim();
  return text === '新しい思い出を追加しました。' ? '' : text;
}

/** The moments of one year, oldest first, with any of `people` (everyone when empty). */
export function momentsOfYear(
  moments: MomentItem[],
  year: number,
  people: MemberId[],
): MomentItem[] {
  return moments
    .filter((m) => yearOf(m) === year)
    .filter((m) => people.length === 0 || m.people.some((id) => people.includes(id)))
    .sort((a, b) => a.capturedAt - b.capturedAt);
}

/** Early in a year people make the book of the year before. */
export function firstYear(years: number[], today: Date): number | undefined {
  const thisYear = today.getFullYear();
  if (today.getMonth() < 3 && years.includes(thisYear - 1)) return thisYear - 1;
  return years.includes(thisYear) ? thisYear : years[0];
}

/** A first choice nobody has to make by hand: every month gets its turn, and within a month the
 * moments someone wrote about, spread over different days and different people. */
export function firstChoice(moments: MomentItem[], most = FIRST_CHOICE): Set<string> {
  if (moments.length <= most) return new Set(moments.map((m) => m.id));

  const months = new Map<number, MomentItem[]>();
  for (const m of moments) months.set(monthOf(m), [...(months.get(monthOf(m)) ?? []), m]);

  const chosen = new Set<string>();
  const perDay = new Map<string, number>();
  const perPerson = new Map<MemberId, number>();
  const worth = (m: MomentItem) => {
    const seen = m.people.map((id) => perPerson.get(id) ?? 0);
    const leastSeen = seen.length > 0 ? Math.min(...seen) : 0;
    return (
      (captionOf(m) ? 3 : 0) +
      Math.min(m.people.length, 4) * 0.25 -
      2 * (perDay.get(m.daySubtitle) ?? 0) -
      leastSeen / most
    );
  };
  while (chosen.size < most) {
    for (const month of months.values()) {
      if (chosen.size >= most || month.length === 0) continue;
      const best = month.reduce((a, b) => (worth(b) > worth(a) ? b : a));
      month.splice(month.indexOf(best), 1);
      chosen.add(best.id);
      perDay.set(best.daySubtitle, (perDay.get(best.daySubtitle) ?? 0) + 1);
      for (const id of best.people) perPerson.set(id, (perPerson.get(id) ?? 0) + 1);
    }
  }
  return chosen;
}

/** The picture for the cover until someone chooses another: the one with the most people. */
export function firstCover(moments: MomentItem[]): MomentItem | undefined {
  return moments.reduce<MomentItem | undefined>(
    (best, m) => (best && best.people.length >= m.people.length ? best : m),
    undefined,
  );
}
