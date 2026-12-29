import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { md5 } from './md5';

test('it is the MD5 everyone else gets, for every length around a block and a chunk', async () => {
  const chunk = 4 * 1024 * 1024;
  const lengths = [0, 1, 55, 56, 57, 63, 64, 65, 119, 120, 128, 1000, chunk, chunk + 60, 9_000_001];
  const bytes = Uint8Array.from({ length: Math.max(...lengths) }, (_, i) => (i * 31 + (i >> 9)) & 255);
  for (const length of lengths) {
    const part = bytes.subarray(0, length);
    const expected = createHash('md5').update(part).digest('hex');
    assert.equal(await md5(new Blob([part])), expected, `${length} bytes`);
  }
});
