import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import type { InitUploadResponse, ResumeUploadResponse } from '../api/client';
import { sendFile } from './sendFile';

const DRIVE = 'https://drive.example/session/1';
const file = new File(['0123456789'], 'clip.mp4', { type: 'video/mp4' });
const init: InitUploadResponse = {
  upload_id: 'u-1',
  backend: 'gdrive',
  media: { mode: 'direct', upload_url: DRIVE, fallback_url: '/api/uploads/u-1/content' },
  thumb: null,
};

interface Sent {
  url: string;
  range?: string;
  size: number;
}

/** What each request does: how many bytes leave, then a status, or nothing for a lost line. */
let network: (sent: Sent) => { moved: number; status?: number };
let resume: () => ResumeUploadResponse | number;
let sent: Sent[];
let asked: number;

class FakeRequest {
  upload: Record<string, (ev: { loaded: number }) => void> = {};
  onload?: () => void;
  onerror?: () => void;
  status = 0;
  withCredentials = false;
  private url = '';
  private headers: Record<string, string> = {};
  open(_method: string, url: string) {
    this.url = url;
  }
  setRequestHeader(name: string, value: string) {
    this.headers[name] = value;
  }
  abort() {}
  send(blob: Blob) {
    const request = { url: this.url, range: this.headers['Content-Range'], size: blob.size };
    sent.push(request);
    // Our cookie must not go to Google.
    assert.equal(this.withCredentials, !this.url.startsWith('https://drive.example'));
    const { moved, status } = network(request);
    queueMicrotask(() => {
      if (moved) this.upload.onprogress({ loaded: moved });
      if (status === undefined) return this.onerror?.();
      this.status = status;
      this.onload?.();
    });
  }
}

const original = { ...globalThis, setTimeout: globalThis.setTimeout, fetch: globalThis.fetch };

beforeEach(() => {
  sent = [];
  asked = 0;
  resume = () => {
    throw new Error('nobody should ask');
  };
  Object.assign(globalThis, {
    XMLHttpRequest: FakeRequest,
    document: { hidden: false },
    setTimeout: (run: () => void, ms: number) => original.setTimeout(run, ms / 1000),
    fetch: async (url: string) => {
      assert.equal(url, '/api/uploads/u-1/resume');
      asked += 1;
      const answer = resume();
      return typeof answer === 'number'
        ? Response.json({ error: 'Upload not found' }, { status: answer })
        : Response.json(answer);
    },
  });
  Object.defineProperty(globalThis.navigator, 'onLine', { value: true, configurable: true });
});

afterEach(() => {
  Object.assign(globalThis, { setTimeout: original.setTimeout, fetch: original.fetch });
});

const nothingYet = { stored: false, received: 0, upload_url: DRIVE };

// First, because one file that reaches Drive shows that this browser can.
test('a browser that cannot reach Drive sends through the server', async () => {
  network = ({ url }) => (url === DRIVE ? { moved: 0 } : { moved: 10, status: 200 });
  resume = () => nothingYet;
  await sendFile(init, file, 'video/mp4', () => undefined);
  assert.deepEqual(
    sent.map((s) => s.url),
    [DRIVE, DRIVE, '/api/uploads/u-1/content'],
  );
  assert.equal(sent[2].range, undefined);
});

test('a file goes straight to Drive', async () => {
  const progress: number[] = [];
  network = () => ({ moved: 10, status: 200 });
  await sendFile(init, file, 'video/mp4', (n) => progress.push(n));
  assert.deepEqual(sent, [{ url: DRIVE, range: 'bytes 0-9/10', size: 10 }]);
  assert.deepEqual(progress, [0, 10]);
  assert.equal(asked, 0);
});

test('after a broken connection only the rest is sent', async () => {
  const progress: number[] = [];
  network = ({ size }) => (size === 10 ? { moved: 6 } : { moved: size, status: 200 });
  // Drive kept less than what left the phone, and moved the upload to another address.
  resume = () => ({ stored: false, received: 4, upload_url: 'https://drive.example/session/2' });
  await sendFile(init, file, 'video/mp4', (n) => progress.push(n));
  assert.deepEqual(sent[1], {
    url: 'https://drive.example/session/2',
    range: 'bytes 4-9/10',
    size: 6,
  });
  assert.deepEqual(progress, [0, 6, 4, 10]);
});

test('a lost last answer does not send the file again', async () => {
  network = () => ({ moved: 10 });
  resume = () => ({ stored: true, received: 10, upload_url: null });
  await sendFile(init, file, 'video/mp4', () => undefined);
  assert.equal(sent.length, 1);
});

test('trying again later asks first how far it got', async () => {
  network = () => ({ moved: 1, status: 200 });
  resume = () => ({ stored: false, received: 9, upload_url: DRIVE });
  await sendFile(init, file, 'video/mp4', () => undefined, undefined, true);
  assert.deepEqual(sent, [{ url: DRIVE, range: 'bytes 9-9/10', size: 1 }]);
});

test('it gives up in Japanese when nothing gets through', async () => {
  network = () => ({ moved: 0 });
  resume = () => nothingYet;
  await assert.rejects(
    sendFile(init, file, 'video/mp4', () => undefined),
    /接続が切れました/,
  );
  assert.equal(sent.length, 5);
});

test('an upload the server does not know is not tried again', async () => {
  network = () => ({ moved: 0 });
  resume = () => 404;
  await assert.rejects(
    sendFile(init, file, 'video/mp4', () => undefined),
    /見つかりませんでした/,
  );
  assert.equal(asked, 1);
});

test('stopping ends it at once', async () => {
  const stop = new AbortController();
  network = () => {
    stop.abort();
    return { moved: 3 };
  };
  await assert.rejects(
    sendFile(init, file, 'video/mp4', () => undefined, stop.signal),
    /中止しました/,
  );
  assert.equal(sent.length, 1);
});
