import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { EncryptedFile, PART_BYTES } from './encrypt';
import { FILE_KEY } from './testFileKey';

const PIECE = 64 * 1024;
const HEADER_BYTES = atob(FILE_KEY.header).length;

const content = (size: number) => new Blob([Uint8Array.from({ length: size }, (_, i) => i % 251)]);

test('the page makes the same encrypted file as the server', async () => {
  const file = new EncryptedFile(content(2 * PIECE + 9), FILE_KEY);
  const bytes = await file.bytes(0, file.size);
  assert.equal(
    createHash('sha256').update(bytes).digest('hex'),
    'b7b39630d0e64fbf6394b38e498a31213f6179410f712e0d41ee67448e30ace8',
  );
});

test('it can go on anywhere', async () => {
  // More pieces than are read at once.
  const file = new EncryptedFile(content(20 * PIECE + 9), FILE_KEY);
  const whole = Buffer.from(await file.bytes(0, file.size));
  const second = HEADER_BYTES + PIECE + 16;
  for (const from of [1, HEADER_BYTES - 1, HEADER_BYTES, second - 1, second, 1_200_000, file.size - 1]) {
    for (const to of [from + 1, Math.min(from + 100_000, file.size), file.size]) {
      const part = Buffer.from(await file.bytes(from, to));
      assert.ok(part.equals(whole.subarray(from, to)), `${from} to ${to}`);
    }
  }
});

test('every size gives a whole number of pieces', async () => {
  for (const [size, pieces] of [
    [0, 1],
    [1, 1],
    [PIECE, 1],
    [PIECE + 1, 2],
    [3 * PIECE, 3],
  ]) {
    const file = new EncryptedFile(content(size), FILE_KEY);
    assert.equal(file.size, HEADER_BYTES + size + pieces * 16);
    assert.equal((await file.part(0)).size, file.size);
  }
});

test('a long video goes in parts that Drive takes', async () => {
  const file = new EncryptedFile(content(PART_BYTES + 5 * PIECE), FILE_KEY);
  assert.equal((await file.part(0)).size, PART_BYTES);
  // After a broken connection the next part ends where one may end.
  const end = 300_000 + (await file.part(300_000)).size;
  assert.equal(end % (256 * 1024), 0);
  assert.equal((await file.part(PART_BYTES)).size, file.size - PART_BYTES);
});

test('a file that cannot be read any more is named so', async () => {
  const gone = content(10);
  gone.slice = () => ({ arrayBuffer: () => Promise.reject(new Error('NotReadableError')) }) as unknown as Blob;
  await assert.rejects(new EncryptedFile(gone, FILE_KEY).part(0), /ファイルを読み込めませんでした/);
});
