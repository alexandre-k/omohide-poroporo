import type { MomentItem } from '../types';
import type { MomentOrder } from './momentPages';

export function formatMomentDates(unixSec: number, now = new Date()) {
  const date = new Date(unixSec * 1000);
  const isToday = date.toDateString() === now.toDateString();
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday = date.toDateString() === yesterday.toDateString();

  const year = date.getFullYear() === now.getFullYear() ? '' : `${date.getFullYear()}年`;
  const shortDate = `${year}${date.getMonth() + 1}月${date.getDate()}日`;
  const hours = String(date.getHours()).padStart(2, '0');
  const mins = String(date.getMinutes()).padStart(2, '0');
  const time = `${hours}:${mins}`;
  const dayGroup = isToday ? '今日' : isYesterday ? '昨日' : shortDate;
  return { dayGroup, daySubtitle: shortDate, time, shortDate, fullDateLabel: `${dayGroup} · ${time}` };
}

/** On a card, under a heading that already names the day it was taken, or was added. */
export function takenLabel(moment: MomentItem, order: MomentOrder): string {
  if (!moment.dateKnown) return '撮影日の記録なし';
  return order === 'posted'
    ? `${moment.shortDate} ${moment.time} 撮影`
    : `${moment.time} 撮影`;
}

/** 2024年8月3日（土） 15:20 */
export function longDate(ms: number): string {
  const date = new Date(ms);
  const weekday = '日月火水木金土'[date.getDay()];
  const { time } = formatMomentDates(ms / 1000);
  return `${date.getFullYear()}年${date.getMonth() + 1}月${date.getDate()}日（${weekday}） ${time}`;
}

export function startOfDay(ms: number): Date {
  const day = new Date(ms);
  day.setHours(0, 0, 0, 0);
  return day;
}

export function nextDay(day: Date): Date {
  return new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1);
}

/** Reads what a date field holds, like 2015-08-03, as that day where the phone is. */
export function dayFromInput(value: string): Date | null {
  const [year, month, day] = value.split('-').map(Number);
  return year && month && day ? new Date(year, month - 1, day) : null;
}

export interface DayGroup {
  key: string;
  label: string;
  subtitle: string;
  items: MomentItem[];
}

/** Splits a sorted list into days: the days photos were taken, or the days they were added. */
export function groupByDay(moments: MomentItem[], order: MomentOrder, now = new Date()): DayGroup[] {
  const groups: DayGroup[] = [];
  for (const item of moments) {
    const at = order === 'posted' ? item.createdAt : item.capturedAt;
    const { dayGroup, shortDate } = formatMomentDates(at / 1000, now);
    let group = groups.at(-1);
    if (group?.key !== shortDate) {
      group = {
        key: shortDate,
        label: order === 'posted' ? `${dayGroup}の追加分` : dayGroup,
        subtitle: dayGroup === shortDate ? '' : shortDate,
        items: [],
      };
      groups.push(group);
    }
    group.items.push(item);
  }
  return groups;
}

/** 0:24 */
export function formatDuration(sec?: number | null): string | undefined {
  if (sec == null || !Number.isFinite(sec)) return undefined;
  const safe = Math.max(0, Math.floor(sec));
  const mins = Math.floor(safe / 60);
  const rem = safe % 60;
  return `${mins}:${rem < 10 ? '0' : ''}${rem}`;
}
