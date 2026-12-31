import assert from 'node:assert/strict';
import { test } from 'node:test';
import { needsReading } from './reading';

test('only a name that is not all kana needs a reading', () => {
  for (const name of ['花子', 'はな子', '佐々木', 'Anna', 'Ａｎｎａ']) {
    assert.ok(needsReading(name), name);
  }
  for (const name of ['', 'はなこ', 'ジロー', 'ﾊﾅｺ', 'みすゞ 2', 'ママ・パパ🌸']) {
    assert.ok(!needsReading(name), name);
  }
});
