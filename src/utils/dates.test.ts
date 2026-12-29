import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { MomentItem } from '../types';
import {
  dayFromInput,
  formatMomentDates,
  groupByDay,
  longDate,
  nextDay,
  startOfDay,
  takenLabel,
} from './dates';

const NOW = new Date(2026, 11, 29, 20, 0);
const seconds = (...at: [number, number, number, number, number]) =>
  new Date(...at).getTime() / 1000;

const taken = (id: string, capturedAt: number, createdAt = capturedAt) =>
  ({ id, capturedAt: capturedAt * 1000, createdAt: createdAt * 1000 }) as MomentItem;

test('a photo from another year says which year', () => {
  assert.equal(formatMomentDates(seconds(2026, 11, 29, 8, 5), NOW).fullDateLabel, '今日 · 08:05');
  assert.equal(formatMomentDates(seconds(2026, 11, 28, 8, 5), NOW).dayGroup, '昨日');
  assert.equal(formatMomentDates(seconds(2026, 7, 3, 8, 5), NOW).shortDate, '8月3日');
  assert.equal(formatMomentDates(seconds(2015, 7, 3, 8, 5), NOW).shortDate, '2015年8月3日');
  assert.equal(formatMomentDates(seconds(2015, 7, 3, 8, 5), NOW).dayGroup, '2015年8月3日');
});

test('the same day of two years makes two groups', () => {
  const groups = groupByDay(
    [
      taken('a', seconds(2026, 7, 3, 9, 0)),
      taken('b', seconds(2026, 7, 3, 8, 0)),
      taken('c', seconds(2015, 7, 3, 9, 0)),
    ],
    'captured',
    NOW,
  );
  assert.deepEqual(
    groups.map((g) => [g.label, g.items.map((m) => m.id).join('')]),
    [
      ['8月3日', 'ab'],
      ['2015年8月3日', 'c'],
    ],
  );
});

test('old photos added today are together when sorted by when they were added', () => {
  const today = seconds(2026, 11, 29, 19, 0);
  const groups = groupByDay(
    [
      taken('a', seconds(2015, 7, 3, 9, 0), today),
      taken('b', seconds(2012, 0, 1, 9, 0), today),
      taken('c', seconds(2026, 11, 28, 9, 0)),
    ],
    'posted',
    NOW,
  );
  assert.deepEqual(
    groups.map((g) => [g.label, g.items.map((m) => m.id).join('')]),
    [
      ['今日の追加分', 'ab'],
      ['昨日の追加分', 'c'],
    ],
  );
});

test('a day begins and ends at midnight where the phone is', () => {
  assert.deepEqual(dayFromInput('2015-08-03'), new Date(2015, 7, 3));
  assert.equal(dayFromInput(''), null);
  assert.deepEqual(startOfDay(new Date(2015, 7, 3, 23, 59).getTime()), new Date(2015, 7, 3));
  assert.deepEqual(nextDay(new Date(2015, 11, 31)), new Date(2016, 0, 1));
});

test('a card says when a photo was taken, and never passes off the upload as that', () => {
  const photo = {
    ...formatMomentDates(new Date(2024, 7, 3, 15, 20).getTime() / 1000, new Date(2026, 11, 30)),
    dateKnown: true,
  } as MomentItem;
  assert.equal(takenLabel(photo, 'captured'), '15:20 撮影');
  assert.equal(takenLabel(photo, 'posted'), '2024年8月3日 15:20 撮影');
  assert.equal(takenLabel({ ...photo, dateKnown: false }, 'captured'), '撮影日の記録なし');
  assert.equal(longDate(new Date(2024, 7, 3, 15, 20).getTime()), '2024年8月3日（土） 15:20');
});
