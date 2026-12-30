import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { EncryptedFile } from '../upload/encrypt';
import { FILE_KEY } from '../upload/testFileKey';
import { DirectMedia, askedOf } from './serve';

const PIECE = 64 * 1024;
const ORIGIN = 'https://album.example';
const DRIVE = 'https://www.googleapis.com/drive/v3/files/f-1?alt=media';
const START = atob(FILE_KEY.header).length;

const plain = Uint8Array.from({ length: 40 * PIECE + 9 }, (_, i) => (i * 7) % 251);
const slice = (from: number, to = plain.length) => Buffer.from(plain.subarray(from, to));

let sealed: Uint8Array;
let now: number;
let direct: number;
let waited: number[];
let media: DirectMedia;
/** What Drive and the server were asked. */
let drive: Array<{ range: string; init: RequestInit }>;
let server: string[];
/** The test changes these. */
let onDrive: (range: string) => Response | Promise<Response> | null;
let onKey: () => Response;

const json = (value: unknown, status = 200) => new Response(JSON.stringify(value), { status });
const pass = (change = {}) =>
  json({
    name: '2026-12-29 2232 3f9a1c.mp4',
    file: {
      url: DRIVE,
      token: 'pass',
      expires_in: 3000,
      start: START,
      key: FILE_KEY.key,
      size: plain.length,
      mime_type: 'video/mp4',
      ...change,
    },
  });

function part(bytes: Uint8Array, range: string): Response {
  const [, from, to] = /^bytes=(\d+)-(\d+)$/.exec(range)!;
  return new Response(Buffer.from(bytes.subarray(Number(from), Number(to) + 1)), { status: 206 });
}

async function fakeFetch(input: string | Request, init: RequestInit = {}): Promise<Response> {
  const url = typeof input === 'string' ? input : input.url;
  init.signal?.throwIfAborted();
  if (url === DRIVE) {
    const range = new Headers(init.headers).get('range')!;
    drive.push({ range, init });
    return (await onDrive(range)) ?? part(sealed, range);
  }
  const path = url.replace(ORIGIN, '');
  server.push(path);
  if (path.endsWith('/direct')) return onKey();
  const range = new Headers(typeof input === 'string' ? init.headers : input.headers).get('range');
  return range ? part(plain, range) : new Response(Buffer.from(plain), { headers: { from: 'server' } });
}

const ask = (path: string, range?: string) =>
  media.answer(new Request(ORIGIN + path, { headers: range ? { Range: range } : {} }));
const bytesOf = async (res: Response) => Buffer.from(await res.arrayBuffer());
const VIDEO = '/api/media/m-1?direct=1';
const isFromServer = (res: Response) => res.headers.get('from') === 'server';

beforeEach(async () => {
  const file = new EncryptedFile(new Blob([plain]), FILE_KEY);
  sealed = await file.bytes(0, file.size);
  now = 0;
  direct = 0;
  waited = [];
  drive = [];
  server = [];
  onDrive = () => null;
  onKey = () => pass();
  media = make();
});
const make = (readsAhead = false) =>
  new DirectMedia({
    origin: ORIGIN,
    fetch: fakeFetch,
    now: () => now,
    wait: async (ms) => {
      waited.push(ms);
      now += ms;
    },
    onDirect: (bytes) => (direct += bytes),
    readsAhead,
  });

test('a whole file comes from Drive, and the server only gives its key', async () => {
  const res = (await ask(VIDEO))!;
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('content-type'), 'video/mp4');
  assert.equal(res.headers.get('content-length'), String(plain.length));
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.ok((await bytesOf(res)).equals(slice(0)));
  assert.deepEqual(server, ['/api/media/m-1/direct']);
  assert.equal(direct, sealed.length - START);
});

test('every part of a video is right, wherever somebody skips to', async () => {
  const end = plain.length - 1;
  for (const [range, from, to] of [
    ['bytes=0-1', 0, 1],
    ['bytes=0-', 0, end],
    [`bytes=${PIECE - 1}-${PIECE}`, PIECE - 1, PIECE],
    [`bytes=${PIECE}-${2 * PIECE - 1}`, PIECE, 2 * PIECE - 1],
    [`bytes=${39 * PIECE + 5}-`, 39 * PIECE + 5, end],
    [`bytes=${end}-${end + 500}`, end, end],
    ['bytes=-20', end - 19, end],
  ] as const) {
    const res = (await ask(VIDEO, range))!;
    assert.equal(res.status, 206, range);
    assert.equal(res.headers.get('content-range'), `bytes ${from}-${to}/${plain.length}`);
    assert.ok((await bytesOf(res)).equals(slice(from, to + 1)), range);
  }
  // The key was asked for once.
  assert.deepEqual(server, ['/api/media/m-1/direct']);
  // Two bytes cost one piece and not the whole video.
  assert.equal(drive[0].range, `bytes=${START}-${START + PIECE + 15}`);
});

test('the pass goes to Drive in a header, and nothing of the album goes with it', async () => {
  await bytesOf((await ask(VIDEO))!);
  for (const { init } of drive) {
    assert.equal(new Headers(init.headers).get('authorization'), 'Bearer pass');
    assert.equal(init.credentials, 'omit');
    assert.equal(init.referrerPolicy, 'no-referrer');
    assert.equal(init.redirect, 'error');
    assert.equal(init.cache, 'no-store');
  }
});

test('only the family\'s own originals are answered here', () => {
  for (const path of [
    '/api/media/m-1',
    '/api/media/m-1?share=t&direct=1',
    '/api/media/m-1?variant=thumb&direct=1',
    '/api/media/m-1/direct?direct=1',
    '/api/family?direct=1',
    '/?direct=1',
  ]) {
    assert.equal(ask(path), null, path);
  }
  assert.equal(media.answer(new Request(`https://other.example${VIDEO}`)), null);
  assert.equal(media.answer(new Request(ORIGIN + VIDEO, { method: 'POST' })), null);
});

test('a file that the server keeps to itself comes from there, without asking each time', async () => {
  onKey = () => json({ file: null, again_in: 300 });
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.equal(server.filter((path) => path.endsWith('/direct')).length, 1);
  now += 301_000;
  onKey = () => pass();
  assert.ok(!isFromServer((await ask(VIDEO))!));
});

test('whoever saves a file waits a little for Drive, and whoever looks at it does not', async () => {
  let asked = 0;
  onKey = () => (++asked < 3 ? json({ file: null, again_in: 3 }) : pass());
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.deepEqual(waited, []);
  asked = 0;
  const res = (await ask('/api/media/m-2?download=1&direct=1'))!;
  assert.deepEqual(waited, [3000, 3000]);
  assert.equal(
    res.headers.get('content-disposition'),
    'attachment; filename="2026-12-29 2232 3f9a1c.mp4"',
  );
  assert.ok((await bytesOf(res)).equals(slice(0)));
});

test('when Drive refuses, the server answers, and for a while nobody asks Drive', async () => {
  onDrive = () => new Response('', { status: 403 });
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.equal(drive.length, 1);
  now += 61_000;
  onDrive = () => null;
  assert.ok(!isFromServer((await ask(VIDEO))!));
});

test('a network without Google Drive is not tried for every file', async () => {
  onDrive = () => Promise.reject(new TypeError('Failed to fetch'));
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.ok(isFromServer((await ask('/api/media/m-2?direct=1'))!));
  assert.equal(drive.length, 1);
});

test('when Drive fails in the middle, the server goes on from there', async () => {
  onDrive = () => (drive.length > 2 ? new Response('', { status: 429 }) : null);
  const res = (await ask(VIDEO))!;
  assert.ok((await bytesOf(res)).equals(slice(0)));
  assert.deepEqual(server, ['/api/media/m-1/direct', '/api/media/m-1']);
  assert.ok(direct > 0 && direct < sealed.length / 2);
});

test('nothing that is not exactly the album\'s file is shown', async () => {
  const changes: Array<[string, (bytes: Uint8Array) => void]> = [
    ['one bit', (b) => (b[START + 100] ^= 1)],
    ['two pieces the other way round', (b) => {
      const size = PIECE + 16;
      const first = b.slice(START, START + size);
      b.copyWithin(START, START + size, START + 2 * size);
      b.set(first, START + size);
    }],
  ];
  const original = sealed;
  for (const [what, change] of changes) {
    sealed = original.slice();
    change(sealed);
    media = make();
    const res = (await ask(VIDEO))!;
    assert.ok(isFromServer(res), what);
    assert.ok((await bytesOf(res)).equals(slice(0)));
  }
  // Cut off at the end of a piece, it is not taken for the whole.
  sealed = original.slice(0, START + 40 * (PIECE + 16));
  onKey = () => pass({ size: 40 * PIECE });
  media = make();
  const res = (await ask(VIDEO, `bytes=${39 * PIECE}-${40 * PIECE - 1}`))!;
  assert.deepEqual(server.slice(-1), ['/api/media/m-1?direct=1']);
  assert.ok((await bytesOf(res)).equals(slice(39 * PIECE, 40 * PIECE)));
  // The key of another file opens nothing.
  sealed = original;
  onKey = () => pass({ key: Buffer.alloc(32, 9).toString('base64') });
  media = make();
  assert.ok(isFromServer((await ask(VIDEO))!));
});

test('after a logout nothing is left, and what was running stops', async () => {
  const res = (await ask(VIDEO))!;
  const reader = res.body!.getReader();
  await reader.read();
  media.forget();
  await assert.rejects(reader.read());
  onKey = () => json({ error: 'Unauthorized' }, 401);
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.equal(server.filter((path) => path.endsWith('/direct')).length, 2);
});

test('somebody who was removed loses the other files, too', async () => {
  await bytesOf((await ask(VIDEO))!);
  onKey = () => json({ error: 'Forbidden' }, 403);
  await ask('/api/media/m-2?direct=1');
  const before = drive.length;
  assert.ok(isFromServer((await ask(VIDEO))!));
  assert.equal(drive.length, before);
});

test('a pass is not used to its last second, and the server is asked again every five minutes', async () => {
  onKey = () => pass({ expires_in: 90 });
  await bytesOf((await ask(VIDEO))!);
  now += 31_000;
  onKey = () => pass();
  await bytesOf((await ask(VIDEO))!);
  now += 301_000;
  await bytesOf((await ask(VIDEO))!);
  assert.equal(server.length, 3);
});

test('a video that is closed is not loaded to its end', async () => {
  const res = (await ask(VIDEO))!;
  const reader = res.body!.getReader();
  await reader.read();
  await reader.cancel();
  await new Promise((done) => setTimeout(done, 5));
  assert.equal(drive.length, 1);
});

test('a browser that reads ahead gets long videos from the server', async () => {
  media = make(true);
  onKey = () => pass({ size: 300 * 1024 * 1024 });
  assert.ok(isFromServer((await ask(VIDEO))!));
  onKey = () => pass();
  assert.ok(!isFromServer((await ask('/api/media/m-2?direct=1'))!));
});

test('an unusual question is for the server', () => {
  for (const range of ['bytes=0-1,5-6', 'bytes=-', 'items=0-1', 'bytes=100-', 'bytes=5-2']) {
    assert.equal(askedOf(range, 100), null, range);
  }
});
