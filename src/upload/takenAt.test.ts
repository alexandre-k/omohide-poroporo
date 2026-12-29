import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readTakenAt } from './takenAt';

const NOW = Date.parse('2026-12-29T12:00:00Z') / 1000;
const COPIED = Date.parse('2026-12-01T00:00:00Z');
const seconds = (iso: string) => Date.parse(iso) / 1000;

const ascii = (text: string) => [...text].map((c) => c.charCodeAt(0));
const u32 = (n: number) => [n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];

/** An EXIF block with the given text fields, in either byte order. */
function exif(fields: Record<number, string>, little = false): number[] {
  const num = (n: number, size: 2 | 4) => {
    const bytes = u32(n).slice(4 - size);
    return little ? bytes.reverse() : bytes;
  };
  const tags = Object.keys(fields).map(Number);
  const details = 26;
  let free = details + 2 + tags.length * 12 + 4;
  const entries: number[] = [];
  const texts: number[] = [];
  for (const tag of tags) {
    const text = ascii(`${fields[tag]}\0`);
    entries.push(...num(tag, 2), ...num(2, 2), ...num(text.length, 4), ...num(free, 4));
    texts.push(...text);
    free += text.length;
  }
  return [
    ...ascii(little ? 'II' : 'MM'),
    ...num(42, 2),
    ...num(8, 4),
    ...[...num(1, 2), ...num(0x8769, 2), ...num(4, 2), ...num(1, 4), ...num(details, 4)],
    ...num(0, 4),
    ...num(tags.length, 2),
    ...entries,
    ...num(0, 4),
    ...texts,
  ];
}

const box = (type: string, body: number[]) => [...u32(body.length + 8), ...ascii(type), ...body];
const mvhd = (iso: string) =>
  box('mvhd', [0, 0, 0, 0, ...u32(seconds(iso) + 2_082_844_800), ...Array(20).fill(0)]);

const file = (bytes: number[], type: string, lastModified = COPIED) =>
  new File([new Uint8Array(bytes)], 'x', { type, lastModified });
const jpeg = (block: number[]) =>
  file([0xff, 0xd8, 0xff, 0xe1, 0, 0, ...ascii('Exif\0\0'), ...block, 0xff, 0xd9], 'image/jpeg');

test('a photo without a time zone counts as Japanese time', async () => {
  for (const little of [true, false]) {
    const taken = await readTakenAt(jpeg(exif({ 0x9003: '2024:08:03 15:20:11' }, little)), NOW);
    assert.deepEqual(taken, { at: seconds('2024-08-03T15:20:11+09:00'), source: 'camera' });
  }
});

test('a photo from abroad keeps its own time zone', async () => {
  const block = exif({ 0x9003: '2024:08:03 23:30:00', 0x9011: '+02:00' });
  assert.equal((await readTakenAt(jpeg(block), NOW)).at, seconds('2024-08-03T23:30:00+02:00'));
});

test('a HEIC photo can keep its date far into the file', async () => {
  const block = exif({ 0x9003: '2024:08:03 15:20:11' });
  const bytes = [...Array(300_000).fill(7), ...ascii('Exif\0\0'), ...block];
  const taken = await readTakenAt(file(bytes, 'image/heic'), NOW);
  assert.equal(taken.at, seconds('2024-08-03T15:20:11+09:00'));
});

test('a video header is found behind the pictures', async () => {
  const bytes = [
    ...box('ftyp', ascii('isom')),
    ...box('mdat', Array(5000).fill(1)),
    ...box('moov', mvhd('2023-01-02T03:04:05Z')),
  ];
  assert.deepEqual(await readTakenAt(file(bytes, 'video/mp4'), NOW), {
    at: seconds('2023-01-02T03:04:05Z'),
    source: 'camera',
  });
});

test('an iPhone video is dated by its recording, not by its conversion', async () => {
  const bytes = box('moov', [
    ...mvhd('2026-12-28T00:00:00Z'),
    ...box('meta', ascii('2024-08-03T15:20:11+0900')),
  ]);
  const taken = await readTakenAt(file(bytes, 'video/quicktime'), NOW);
  assert.equal(taken.at, seconds('2024-08-03T15:20:11+09:00'));
});

test('without a believable date the date of the file counts, and is marked', async () => {
  const guess = { at: COPIED / 1000, source: 'file' };
  const files = [
    jpeg(exif({})),
    jpeg(exif({ 0x9003: '0000:00:00 00:00:00' })),
    jpeg(exif({ 0x9003: '2031:01:01 00:00:00' })),
    file([1, 2, 3], 'image/png'),
    file([], 'video/mp4'),
    file(box('moov', box('mvhd', Array(30).fill(0))), 'video/mp4'),
    file([0, 0, 0, 1, 0x6d, 0x6f, 0x6f, 0x76], 'video/mp4'),
  ];
  for (const f of files) assert.deepEqual(await readTakenAt(f, NOW), guess);
  assert.equal((await readTakenAt(file([], 'image/png', 0), NOW)).at, NOW);
});
