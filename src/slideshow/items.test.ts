import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import {
  countLabel,
  dayLabel,
  mapSlideshowItem,
  refreshed,
  select,
  shuffled,
  yearsIn,
  type SlideshowItemDto,
} from './items';

const dto = (id: string, over: Partial<SlideshowItemDto> = {}) =>
  mapSlideshowItem(
    {
      id,
      type: 'video',
      duration_sec: 10,
      caption: '',
      day: '2026-05-05',
      day_known: true,
      people: ['sora'],
      has_thumb: true,
      ...over,
    },
    (path) => `https://album.test${path}`,
  );

const items = [
  dto('a', { day: '2024-12-31', people: ['sora', 'hanako'] }),
  dto('b', { day: '2025-01-01', type: 'photo', people: ['hanako'] }),
  dto('c', { day: '2026-08-04' }),
];
const ids = (list: Array<{ id: string }>) => list.map((item) => item.id).join('');

describe('choosing what to play', () => {
  test('by person, by year, and by both', () => {
    assert.equal(ids(select(items, { person: null, year: null })), 'abc');
    assert.equal(ids(select(items, { person: 'sora', year: null })), 'ac');
    assert.equal(ids(select(items, { person: null, year: '2025' })), 'b');
    assert.equal(ids(select(items, { person: 'sora', year: '2025' })), '');
  });

  test('offers the years there are, newest first', () => {
    assert.deepEqual(yearsIn(items), ['2026', '2025', '2024']);
    assert.deepEqual(yearsIn(select(items, { person: 'sora', year: null })), ['2026', '2024']);
  });

  test('mixing the order keeps every item once', () => {
    const mixed = shuffled(items, () => 0);
    assert.notEqual(ids(mixed), 'abc');
    assert.deepEqual([...mixed].sort((a, b) => a.id.localeCompare(b.id)), items);
    assert.equal(ids(items), 'abc');
  });
});

describe('a running show gets the latest album', () => {
  const [a, b, c] = items;
  const added = dto('n', { day: '2020-01-01' });

  test('a new photo comes right after the current one, wherever its date belongs', () => {
    assert.equal(ids(refreshed([a, b, c], [added, a, b, c], 'b')), 'abnc');
    assert.equal(ids(refreshed([c, a, b], [added, a, b, c], 'b')), 'cabn');
  });

  test('deleted ones go and edited ones change, in the order of the show', () => {
    const edited = { ...a, caption: '直した' };
    const result = refreshed([c, b, a], [edited, c], 'c');
    assert.equal(ids(result), 'ca');
    assert.equal(result[1].caption, '直した');
  });

  test('new ones still come when the current one was deleted', () => {
    assert.equal(ids(refreshed([a, b, c], [added, a, c], 'b')), 'anc');
  });
});

test('says dates and counts in Japanese', () => {
  assert.equal(dayLabel('2026-08-04'), '2026年8月4日');
  assert.equal(countLabel(items), '動画2本・写真1枚');
  assert.equal(countLabel(items.slice(2)), '動画1本');
});

test('without a preview it never asks for one, since the server would send the original', () => {
  assert.equal(dto('a').stillUrl, 'https://album.test/api/media/a?variant=thumb');
  assert.equal(dto('a', { has_thumb: false }).stillUrl, null);
});
