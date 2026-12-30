import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { api, ApiError, mapOnThisDayDto, uploadBlobWithProgress } from './client';

type Listener = ((ev: { loaded: number }) => void) | null;

class FakeRequest {
  static last: FakeRequest;
  upload: { onprogress: Listener; onload: (() => void) | null } = {
    onprogress: null,
    onload: null,
  };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  status = 0;
  aborted = false;
  withCredentials = false;
  open() {}
  setRequestHeader() {}
  send() {
    FakeRequest.last = this;
  }
  abort() {
    this.aborted = true;
  }
  answer(status: number) {
    this.status = status;
    this.onload?.();
  }
}

const original = {
  xhr: globalThis.XMLHttpRequest,
  fetch: globalThis.fetch,
  setTimeout: globalThis.setTimeout,
  window: globalThis.window,
};
const file = new Blob(['0123456789']);
const target = { mode: 'proxy', upload_url: '/api/uploads/u/content' } as const;

beforeEach(() => {
  globalThis.XMLHttpRequest = FakeRequest as unknown as typeof XMLHttpRequest;
  globalThis.setTimeout = ((run: () => void) =>
    original.setTimeout(run, 20)) as unknown as typeof setTimeout;
});

afterEach(() => {
  globalThis.XMLHttpRequest = original.xhr;
  globalThis.fetch = original.fetch;
  globalThis.setTimeout = original.setTimeout;
  globalThis.window = original.window;
});

test('an upload reports its bytes and ends when the server has stored it', async () => {
  const sent: number[] = [];
  const upload = uploadBlobWithProgress(target, file, 'image/jpeg', (n) => sent.push(n));
  const request = FakeRequest.last;
  request.upload.onprogress?.({ loaded: 4 });
  request.upload.onload?.();
  request.answer(200);
  await upload;
  assert.deepEqual(sent, [4, 10]);
});

test('an upload that stops moving ends with an error', async () => {
  const upload = uploadBlobWithProgress(target, file, 'image/jpeg');
  await assert.rejects(upload, /送信が止まりました/);
  assert.ok(FakeRequest.last.aborted);
});

test('an upload the server never answers ends with an error', async () => {
  const upload = uploadBlobWithProgress(target, file, 'image/jpeg');
  FakeRequest.last.upload.onload?.();
  await assert.rejects(upload, /保存の確認ができませんでした/);
});

test('a file the site refuses as too large says so', async () => {
  const upload = uploadBlobWithProgress(target, file, 'video/mp4');
  FakeRequest.last.answer(413);
  await assert.rejects(upload, (e) => e instanceof ApiError && /大きすぎて/.test(e.message));
});

test('a request the server never answers ends with an error', async () => {
  globalThis.fetch = ((_url: string, init: RequestInit) =>
    new Promise((_resolve, reject) => {
      init.signal?.addEventListener('abort', () => reject(new Error('aborted')));
    })) as unknown as typeof fetch;
  await assert.rejects(api.getMe(), /応答がありません/);
});

test('photos from past years say how long ago and which year they are from', () => {
  Object.assign(globalThis, { window: { location: { origin: 'https://album.test' } } });
  const taken = new Date(2023, 11, 29, 9, 5).getTime() / 1000;
  const memories = mapOnThisDayDto({
    day: '2026-12-29',
    years: [
      {
        year: 2023,
        years_ago: 3,
        moments: [
          {
            id: 'm-1',
            author_id: 'hanako',
            author_name: '見本 花子',
            author_avatar: '',
            people: ['sora'],
            type: 'photo',
            title: 't',
            caption: 'c',
            image_url: '/thumb',
            has_preview: true,
            media_url: '/full',
            screen_url: '/screen',
            captured_at: taken,
            date_known: true,
            created_at: taken + 1,
            place: '京都府 京都市左京区',
            latitude: 35.03,
            longitude: 135.78,
            camera: null,
          },
        ],
      },
    ],
  });
  assert.equal(memories.title, 'あの日の思い出（12月29日）');
  assert.equal(memories.items[0].yearsAgoLabel, '3年前');
  assert.equal(memories.items[0].moment.fullDateLabel, '2023年12月29日 · 09:05');
  assert.deepEqual(memories.items[0].moment.place, {
    name: '京都府 京都市左京区',
    latitude: 35.03,
    longitude: 135.78,
  });
  assert.equal(memories.items[0].moment.camera, undefined);
});

test('the timeline asks for one part of the chosen people and reads where the next begins', async () => {
  const asked: string[] = [];
  globalThis.window = { location: { origin: 'https://album.test' } } as typeof window;
  globalThis.fetch = (async (url: string) => {
    asked.push(url);
    const moment = { id: 'm-1', people: ['sora'], captured_at: -86_400, created_at: 1_798_551_120 };
    return Response.json({ moments: [moment], next_cursor: '5.7', total: 40 });
  }) as unknown as typeof fetch;

  const first = await api.getMomentPage({ people: [], order: 'captured' }, null);
  assert.deepEqual([first.nextCursor, first.total], ['5.7', 40]);
  assert.equal(first.moments[0].capturedAt, -86_400_000);
  await api.getMomentPage({ people: ['sora', 'taro'], type: 'video', order: 'posted' }, '5.7');
  await api.getMomentPage({ people: [], order: 'captured', text: '海 山', before: 9 }, null);
  await api.getMomentPage({ people: [], order: 'captured', before: 9 }, '5.7', 'newer');
  assert.deepEqual(asked, [
    '/api/moments?order=captured',
    '/api/moments?order=posted&person=sora%2Ctaro&type=video&cursor=5.7',
    '/api/moments?order=captured&text=%E6%B5%B7+%E5%B1%B1&before=9',
    '/api/moments?order=captured&cursor=5.7&direction=newer',
  ]);
});
