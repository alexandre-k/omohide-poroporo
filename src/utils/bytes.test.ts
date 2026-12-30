import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bytesLabel } from './bytes';

test('sizes read as in Google’s own apps', () => {
  const GB = 1024 ** 3;
  assert.equal(bytesLabel(15 * GB), '15 GB');
  assert.equal(bytesLabel(43.27 * GB), '43.3 GB');
  assert.equal(bytesLabel(412.6 * GB), '413 GB');
  assert.equal(bytesLabel(2 * 1024 * GB), '2 TB');
  assert.equal(bytesLabel(1.26 * 1024 * GB), '1.3 TB');
});

test('small ones too', () => {
  assert.equal(bytesLabel(0), '0 MB');
  assert.equal(bytesLabel(350 * 1024 ** 2), '350 MB');
  assert.equal(bytesLabel(1023.7 * 1024 ** 2), '1 GB');
});
