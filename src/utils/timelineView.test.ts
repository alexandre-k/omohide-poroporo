import assert from 'node:assert/strict';
import { test } from 'node:test';
import { inOrder, isNarrowed, narrow, toQuery, WHOLE_TIMELINE } from './timelineView';

const AUGUST_3 = new Date(2015, 7, 3);
const midnightAfter = new Date(2015, 7, 4).getTime() / 1000;

test('words, people and a day narrow the timeline together', () => {
  const view = {
    ...narrow(narrow(WHOLE_TIMELINE, { people: ['sora'] }), { text: '海' }),
    jump: { shown: AUGUST_3 },
  };
  assert.deepEqual(toQuery(view), {
    people: ['sora'],
    order: 'captured',
    text: '海',
    before: midnightAfter,
  });
  assert.deepEqual([isNarrowed(view), isNarrowed(WHOLE_TIMELINE)], [true, false]);
});

test('another choice of people stays at the day, but no longer says what was missing', () => {
  const jumped = { ...WHOLE_TIMELINE, jump: { shown: AUGUST_3, missed: new Date(2015, 7, 5) } };
  assert.deepEqual(narrow(jumped, { people: ['sora'] }).jump, { shown: AUGUST_3 });
});

test('changing the order starts at the top again, since a day means the day it was taken', () => {
  const jumped = { ...WHOLE_TIMELINE, jump: { shown: AUGUST_3 } };
  assert.deepEqual(inOrder(jumped, 'posted'), { ...WHOLE_TIMELINE, order: 'posted' });
});
