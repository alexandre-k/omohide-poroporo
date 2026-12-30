import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import {
  inOrder,
  mapSlideshowItem,
  refreshed,
  select,
  shuffled,
  takenLabel,
  withItems,
  yearsIn,
  type SlideshowItemDto,
} from './items';

const dto = (id: string, over: Partial<SlideshowItemDto> = {}, fullSize = false) =>
  mapSlideshowItem(
    {
      id,
      author_name: 'はなこ',
      author_avatar: '',
      type: 'video',
      duration_sec: 10,
      caption: '',
      day: '2026-05-05',
      time: '10:30',
      day_known: true,
      people: ['sora'],
      has_thumb: true,
      has_screen: false,
      ...over,
    },
    (path) => `https://album.test${path}`,
    fullSize,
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

  test('a person or a year that has nothing any more is let go', () => {
    assert.deepEqual(withItems(items, { person: 'sora', year: '2026' }), {
      person: 'sora',
      year: '2026',
    });
    assert.deepEqual(withItems(items, { person: 'sora', year: '2025' }), {
      person: 'sora',
      year: null,
    });
    assert.deepEqual(withItems(items, { person: 'gone', year: '2025' }), {
      person: null,
      year: '2025',
    });
  });

  test('begins with the newest, unless asked otherwise', () => {
    assert.equal(ids(inOrder(items, 'newest')), 'cba');
    assert.equal(ids(inOrder(items, 'oldest')), 'abc');
    assert.equal(inOrder(items, 'mixed').length, 3);
    assert.equal(ids(items), 'abc');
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

test('says when it was taken, going by the day in Japan', () => {
  // 0:30 on January 2 in Japan.
  const now = new Date('2026-01-01T15:30:00Z');
  const taken = (day: string, dayKnown = true) => takenLabel({ day, time: '09:05', dayKnown }, now);
  assert.equal(taken('2026-01-02'), '今日 09:05');
  assert.equal(taken('2026-01-01'), '昨日 09:05');
  assert.equal(taken('2025-12-31'), '2025年12月31日');
  assert.equal(taken('2026-01-02', false), null);
  assert.equal(
    takenLabel({ day: '2026-08-04', time: '14:14', dayKnown: true }, new Date('2026-12-29T00:00:00Z')),
    '8月4日 14:14',
  );
});

test('says how long a video is, when that is known', () => {
  assert.equal(dto('a', { duration_sec: 84 }).length, '1:24');
  assert.equal(dto('a', { duration_sec: null }).length, null);
  assert.equal(dto('a', { type: 'photo', duration_sec: null }).length, null);
});

test('without a preview it never asks for one, since the server would send the original', () => {
  assert.equal(dto('a').stillUrl, 'https://album.test/api/media/a?variant=thumb');
  assert.equal(dto('a', { has_thumb: false }).stillUrl, null);
});

test('takes the copy of a photo, unless there is none or the screen is larger', () => {
  const original = 'https://album.test/api/media/a';
  const photo = { type: 'photo', has_screen: true } as const;
  assert.equal(dto('a', photo).mediaUrl, `${original}?variant=screen`);
  assert.equal(dto('a', photo, true).mediaUrl, original);
  assert.equal(dto('a', { type: 'photo' }).mediaUrl, original);
  assert.deepEqual(
    [dto('a', photo), dto('a', { type: 'photo' }), dto('a')].map((item) => item.lacksCopy),
    [false, true, false],
  );
});
