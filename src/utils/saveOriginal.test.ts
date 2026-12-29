import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import type { MomentItem } from '../types';
import { SHEET_LIMIT_BYTES, needsShareSheet, readForShareSheet } from './saveOriginal';

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

const photo = { id: 'm1', type: 'photo' } as MomentItem;
const video = { id: 'm2', type: 'video' } as MomentItem;

/** An answer with these parts, that notes how many were read and whether it was given up. */
function answer(parts: string[], headers: Record<string, string>, status = 200) {
  const seen = { read: 0, cancelled: false, url: '' };
  const body = new ReadableStream(
    {
      pull(controller) {
        const part = parts[seen.read];
        if (part === undefined) return controller.close();
        seen.read += 1;
        controller.enqueue(new TextEncoder().encode(part));
      },
      cancel() {
        seen.cancelled = true;
      },
    },
    { highWaterMark: 0 },
  );
  globalThis.fetch = (async (url: string) => {
    seen.url = url;
    return new Response(body, { headers, status });
  }) as unknown as typeof fetch;
  return seen;
}

const read = (moment: MomentItem, onProgress: (fraction: number) => void = () => {}) =>
  readForShareSheet(moment, new AbortController().signal, onProgress);

test('a photo is read whole, with the name the server gives', async () => {
  const seen = answer(['med', 'ia'], {
    'Content-Length': '5',
    'Content-Type': 'image/jpeg',
    'Content-Disposition': 'attachment; filename="2026-12-29 2232 3f9a1c.jpg"',
  });
  const progress: number[] = [];
  const file = await read(photo, (fraction) => progress.push(fraction));
  assert.equal(seen.url, '/api/media/m1?download=1');
  assert.equal(file?.name, '2026-12-29 2232 3f9a1c.jpg');
  assert.equal(file?.type, 'image/jpeg');
  assert.equal(await file?.text(), 'media');
  assert.deepEqual(progress, [0.6, 1]);
});

test('a long video is not read into memory', async () => {
  for (const headers of [{ 'Content-Length': String(SHEET_LIMIT_BYTES + 1) }, {}]) {
    const seen = answer(['x'], headers as Record<string, string>);
    assert.equal(await read(video), null);
    assert.equal(seen.read, 0);
    assert.equal(seen.cancelled, true);
  }
});

test('half a photo or an error is never saved as if it were the photo', async () => {
  answer(['med'], { 'Content-Length': '5' });
  await assert.rejects(read(photo));
  answer(['{"error":"gone"}'], {}, 404);
  await assert.rejects(read(photo));
});

test('only iPhones and iPads need the share sheet', () => {
  const nav = (userAgent: string, maxTouchPoints: number, canShare = true) =>
    ({ userAgent, maxTouchPoints, canShare: () => canShare }) as unknown as Navigator;
  assert.equal(needsShareSheet(nav('Mozilla/5.0 (iPhone; CPU iPhone OS 26_0)', 5)), true);
  assert.equal(needsShareSheet(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X)', 5)), true);
  assert.equal(needsShareSheet(nav('Mozilla/5.0 (Macintosh; Intel Mac OS X)', 0)), false);
  assert.equal(needsShareSheet(nav('Mozilla/5.0 (Linux; Android 16)', 5)), false);
  assert.equal(needsShareSheet(nav('Mozilla/5.0 (iPhone; CPU iPhone OS 14_0)', 5, false)), false);
});
