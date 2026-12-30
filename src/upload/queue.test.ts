import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { ApiError } from '../api/client';
import type { MomentItem } from '../types';
import { MAX_BATCH, UploadQueue, similarPost, type BatchResult, type QueueDeps } from './queue';
import type { DuplicateMatches } from '../api/client';
import type { FileKey } from './encrypt';
import { isFinal } from './sendFile';

type Commit = Parameters<QueueDeps['api']['commitMoment']>[0];

/** A server and a phone whose uploads finish when the test says so. */
class World {
  inits = 0;
  commits: Commit[] = [];
  announced: string[][] = [];
  saved = new Map<string, string>();
  running = new Map<string, { done: () => void; fail: (err: Error) => void }>();
  mostAtOnce = 0;
  autoSend = true;
  encryption?: FileKey;
  /** Upload and file, each time one was sent. */
  sentUnder: Array<[string, string]> = [];
  offline = false;
  refuse: (name: string) => Error | undefined = () => undefined;
  refuseCommit: () => Error | undefined = () => undefined;
  finished: BatchResult[] = [];
  posted: string[] = [];

  matches: DuplicateMatches[] | Error = [];
  asked: Array<{ size_bytes: number; captured_at?: number }> = [];
  hashed: string[] = [];
  /** Post and file of each photo that a smaller copy was made of. */
  copied: Array<[string, string]> = [];

  readonly deps: QueueDeps = {
    api: {
      findDuplicates: async (files) => {
        this.asked = files;
        if (this.matches instanceof Error) throw this.matches;
        return this.matches;
      },
      initUpload: async () => ({
        upload_id: `u-${this.inits++}`,
        backend: 'gdrive',
        media: {
          mode: 'direct',
          upload_url: 'https://drive.example',
          encryption: this.encryption,
        },
        thumb: { mode: 'proxy', upload_url: '/thumb' },
      }),
      commitMoment: async (commit) => {
        const err = this.refuseCommit();
        if (err) throw err;
        this.commits.push(commit);
        return { id: `m-${commit.upload_id}` } as MomentItem;
      },
      announceMoments: async (ids) => {
        if (this.offline) throw new Error('offline');
        this.announced.push(ids);
        return { ok: true, announced: true };
      },
    },
    sendFile: (init, file, _mime, onProgress, signal) => {
      this.sentUnder.push([init.upload_id, file.name]);
      const err = this.refuse(file.name);
      if (err) return Promise.reject(err);
      if (this.autoSend) {
        onProgress(file.size);
        return Promise.resolve();
      }
      return new Promise((resolve, reject) => {
        const end = (settle: () => void) => () => {
          this.running.delete(file.name);
          settle();
        };
        this.running.set(file.name, {
          done: end(resolve),
          fail: (reason) => end(() => reject(reason))(),
        });
        this.mostAtOnce = Math.max(this.mostAtOnce, this.running.size);
        signal?.addEventListener('abort', end(() => reject(new Error('stopped'))));
      });
    },
    withRetries: (run) => run(),
    isFinal,
    uploadBlob: async () => undefined,
    createThumbnail: async () => ({ blob: new Blob(['small'], { type: 'image/webp' }) }),
    thumbnailMimeType: () => 'image/webp',
    readTakenAt: async (file) => ({ at: file.lastModified / 1000, source: 'camera' }),
    makeScreenCopy: async (id, file) => void this.copied.push([id, file.name]),
    md5: async (file) => {
      this.hashed.push((file as File).name);
      return `md5 of ${await file.text()}`;
    },
    storage: {
      getItem: (key) => this.saved.get(key) ?? null,
      setItem: (key, value) => void this.saved.set(key, value),
      removeItem: (key) => void this.saved.delete(key),
    },
  };

  queue(): UploadQueue {
    const queue = new UploadQueue(this.deps);
    queue.onFinished = (result) => this.finished.push(result);
    queue.onPosted = (moment) => this.posted.push(moment.id);
    return queue;
  }
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const photo = (n: number) =>
  new File([`photo ${n}`], `${n}.jpg`, { type: 'image/jpeg', lastModified: n * 1000 });
const photos = (count: number) => Array.from({ length: count }, (_, i) => photo(i));
const names = (queue: UploadQueue) => queue.getState().items.map((i) => i.file.name);

let live: Set<string>;
const { createObjectURL, revokeObjectURL } = URL;
beforeEach(() => {
  live = new Set();
  let n = 0;
  URL.createObjectURL = () => {
    const url = `blob:${n++}`;
    live.add(url);
    return url;
  };
  URL.revokeObjectURL = (url) => void live.delete(url);
});
afterEach(() => Object.assign(URL, { createObjectURL, revokeObjectURL }));

test('every picked file is posted, with one notification', async () => {
  const world = new World();
  const queue = world.queue();
  queue.add([...photos(30), new File(['v'], 'v.mp4', { type: 'video/mp4' })]);
  await settle();
  assert.equal(world.commits.length, 0, 'nothing is posted before Post is pressed');
  assert.ok(queue.getState().items.every((i) => i.status === 'sent' && i.previewUrl));

  const [first, second] = queue.getState().items.map((i) => i.id);
  queue.tag([first, second], 'sora', true);
  queue.tag([first], 'taro', true);
  queue.tag([second], 'sora', false);
  queue.setCaption('運動会');
  queue.setItemCaption(second, 'お弁当');
  queue.post();
  await settle();

  assert.equal(world.commits.length, 31);
  assert.equal(world.copied.length, 30, 'every photo, and not the video');
  assert.deepEqual(world.copied[0], [world.posted[0], '0.jpg']);
  assert.deepEqual(world.commits[0].people, ['sora', 'taro']);
  assert.deepEqual(world.commits[1].people, []);
  assert.deepEqual(
    world.commits.slice(0, 3).map((c) => c.caption),
    ['運動会', 'お弁当', '運動会'],
  );
  assert.equal(world.commits[7].captured_at, 7);
  assert.equal(world.commits[7].date_is_guess, false);
  assert.ok(world.commits.every((c) => !c.notify_subscribers && c.has_thumb));
  assert.deepEqual(world.announced, [world.posted]);
  assert.deepEqual(world.finished, [{ photos: 30, videos: 1, notification: 'told' }]);
  assert.deepEqual(names(queue), []);
  assert.equal(queue.getState().caption, '');
  assert.equal(live.size, 0, 'no preview is left in memory');
  assert.equal(world.saved.size, 0);
});

test('a date that only the file had is sent as a guess', async () => {
  const world = new World();
  world.deps.readTakenAt = async () => ({ at: 7, source: 'file' });
  const queue = world.queue();
  queue.add(photos(1));
  queue.post();
  await settle();
  assert.equal(world.commits[0].captured_at, 7);
  assert.equal(world.commits[0].date_is_guess, true);
});

test('two files are sent at a time, and people can be tagged meanwhile', async () => {
  const world = new World();
  world.autoSend = false;
  const queue = world.queue();
  queue.add(photos(4));
  await settle();
  assert.deepEqual([...world.running.keys()], ['0.jpg', '1.jpg']);
  queue.tag(queue.getState().items.map((i) => i.id), 'hanako', true);

  // Posted while files are still on their way: each follows as it arrives.
  queue.post();
  world.running.get('1.jpg')!.done();
  await settle();
  assert.equal(world.commits.length, 1);
  assert.equal(world.announced.length, 0);
  while (world.running.size) {
    [...world.running.values()][0].done();
    await settle();
  }
  assert.equal(world.mostAtOnce, 2);
  assert.ok(world.commits.every((c) => c.people[0] === 'hanako'));
  assert.equal(world.announced[0].length, 4);
});

test('one bad file holds up nothing and follows later without a second notification', async () => {
  const world = new World();
  const queue = world.queue();
  world.refuse = (name) => (name === '1.jpg' ? new Error('接続が切れました') : undefined);
  queue.add(photos(3));
  queue.post();
  await settle();
  assert.equal(world.commits.length, 2);
  assert.deepEqual(names(queue), ['1.jpg']);
  assert.equal(queue.getState().items[0].error, '接続が切れました');
  assert.equal(queue.getState().posting, false);

  world.refuse = () => undefined;
  queue.post();
  await settle();
  assert.equal(world.commits.length, 3);
  assert.equal(world.inits, 3, 'the upload that broke goes on');
  assert.equal(world.announced.length, 1);
  assert.deepEqual(
    world.finished.map((r) => r.notification),
    ['told', 'earlier'],
  );
});

test('an upload the server refuses starts over when tried again', async () => {
  const world = new World();
  const queue = world.queue();
  world.refuseCommit = () => new ApiError(400, '届いていません');
  queue.add(photos(1));
  queue.post();
  await settle();
  assert.equal(queue.getState().items[0].status, 'failed');
  assert.equal(world.finished.length, 0);
  world.refuseCommit = () => undefined;
  queue.post();
  await settle();
  assert.equal(world.inits, 2);
  assert.equal(world.commits.length, 1);
  assert.equal(world.announced.length, 1);
});

test('when nothing gets through the rest is not tried', async () => {
  const world = new World();
  const queue = world.queue();
  let tried = 0;
  world.refuse = () => {
    tried += 1;
    return new Error('down');
  };
  queue.add(photos(50));
  await settle();
  assert.ok(tried <= 4, `${tried}`);
  assert.ok(queue.getState().items.every((i) => i.status === 'failed'));
});

test('stopping keeps what is posted and leaves the rest', async () => {
  const world = new World();
  world.autoSend = false;
  const queue = world.queue();
  queue.add(photos(3));
  await settle();
  queue.post();
  world.running.get('0.jpg')!.done();
  await settle();
  queue.stopPosting();
  await settle();
  assert.equal(queue.getState().posting, false);
  assert.deepEqual(names(queue), ['1.jpg', '2.jpg']);
  assert.deepEqual(world.announced, [['m-u-0']]);

  // They go on being sent, but are not posted.
  world.running.get('1.jpg')!.done();
  await settle();
  assert.equal(world.commits.length, 1);
});

test('stopping while a photo is being posted counts that photo', async () => {
  const world = new World();
  const queue = world.queue();
  queue.add(photos(5));
  await settle();
  queue.post();
  queue.stopPosting();
  await settle();
  assert.deepEqual(world.announced, [world.posted]);
  assert.equal(world.posted.length + names(queue).length, 5);
});

const nothing: DuplicateMatches = { same_size: [], same_time: [] };
const stored = (content: string): DuplicateMatches => ({
  same_size: [{ image_url: '/in-album.webp', md5: `md5 of ${content}` }],
  same_time: [],
});

test('a file the album has is left out, and can be added anyway', async () => {
  const world = new World();
  const queue = world.queue();
  world.matches = [stored('photo 0'), stored('something else'), nothing];
  queue.add([photo(0), photo(1), new File(['longer'], 'v.mov', { type: 'video/quicktime' })]);
  await settle();
  assert.deepEqual(names(queue), ['1.jpg', 'v.mov']);
  const [skipped] = queue.getState().skipped;
  assert.equal(skipped.file.name, '0.jpg');
  assert.equal(skipped.imageUrl, '/in-album.webp');
  assert.equal(world.inits, 2, 'the one left out was never sent');
  assert.ok(!world.hashed.includes('v.mov'), 'another size needs no reading');

  queue.addAnyway(skipped.id);
  await settle();
  assert.deepEqual(names(queue), ['1.jpg', 'v.mov', '0.jpg']);
  assert.ok(queue.getState().items.every((i) => i.status === 'sent' && i.takenAt));
  assert.equal(queue.getState().skipped.length, 0);
});

test('the same file under two names is taken once', async () => {
  const world = new World();
  const queue = world.queue();
  queue.add([new File(['same'], 'a.jpg'), new File(['same'], 'b.jpg'), new File(['else'], 'c.jpg')]);
  await settle();
  assert.deepEqual(names(queue), ['a.jpg', 'c.jpg']);
  assert.equal(queue.getState().skipped[0].imageUrl, null);
});

test('a post from the same second is only marked', async () => {
  const world = new World();
  const queue = world.queue();
  const at = (duration_sec: number | null) => [{ image_url: '/x.webp', duration_sec }];
  world.matches = [
    { same_size: [], same_time: at(24) },
    { same_size: [], same_time: at(80) },
    { same_size: [], same_time: at(null) },
  ];
  queue.add(photos(3));
  await settle();
  assert.equal(world.asked[2].captured_at, 2);
  const items = queue.getState().items.map((item) => ({ ...item, durationSec: 25 }));
  assert.deepEqual(
    items.map((item) => similarPost(item)?.imageUrl),
    ['/x.webp', undefined, '/x.webp'],
  );
  queue.post();
  await settle();
  assert.equal(world.commits.length, 3);
});

test('without an answer about duplicates everything is taken', async () => {
  const world = new World();
  const queue = world.queue();
  world.matches = new Error('down');
  queue.add(photos(3));
  queue.post();
  await settle();
  assert.equal(world.commits.length, 3);
});

test('a batch of nothing but duplicates ends quietly', async () => {
  const world = new World();
  const queue = world.queue();
  world.matches = [stored('photo 0')];
  queue.add(photos(1));
  queue.post();
  await settle();
  const { posting, items, skipped } = queue.getState();
  assert.deepEqual([posting, items.length, skipped.length], [false, 0, 1]);
  assert.equal(world.announced.length + world.finished.length, 0);
});

test('a batch has a limit, and says what it left out', () => {
  const world = new World();
  world.autoSend = false;
  const queue = world.queue();
  queue.add(photos(MAX_BATCH + 20));
  assert.equal(queue.getState().items.length, MAX_BATCH);
  assert.match(queue.getState().pickNotice!, /100件まで.*20件は追加していません/);

  queue.clear();
  queue.add([photo(1), photo(1), new File(['x'], 'x.pdf', { type: 'application/pdf' })]);
  assert.deepEqual(names(queue), ['1.jpg']);
  assert.match(queue.getState().pickNotice!, /すでに選んである1件.*写真でも動画でもない1件/);
  queue.add([photo(2)]);
  assert.equal(queue.getState().pickNotice, null);
});

test('a removed file stops being sent', async () => {
  const world = new World();
  world.autoSend = false;
  const queue = world.queue();
  queue.add(photos(3));
  await settle();
  queue.remove(queue.getState().items[0].id);
  await settle();
  assert.deepEqual([...world.running.keys()], ['1.jpg', '2.jpg']);
});

test('a notification that could not go out goes out on the next visit', async () => {
  const world = new World();
  const queue = world.queue();
  world.offline = true;
  queue.add(photos(2));
  queue.post();
  await settle();
  assert.equal(world.finished[0].notification, 'later');

  world.offline = false;
  await world.queue().announceLeftOver();
  assert.deepEqual(world.announced, [world.posted]);
  await world.queue().announceLeftOver();
  assert.equal(world.announced.length, 1);
});

test('without the switch nobody is told, now or later', async () => {
  const world = new World();
  const queue = world.queue();
  queue.setNotify(false);
  queue.add(photos(2));
  queue.post();
  await settle();
  await world.queue().announceLeftOver();
  assert.equal(world.announced.length, 0);
  assert.equal(world.finished[0].notification, 'off');
});

test('a file that is encrypted is posted with its MD5, to be found again', async () => {
  const world = new World();
  world.encryption = { header: '', key: '' };
  const queue = world.queue();
  queue.add([photo(1)]);
  await settle();
  queue.post();
  await settle();
  assert.equal(world.commits[0].md5, 'md5 of photo 1');

  const plain = new World();
  const other = plain.queue();
  other.add([photo(1)]);
  await settle();
  other.post();
  await settle();
  assert.equal(plain.commits[0].md5, undefined);
  assert.deepEqual(plain.hashed, []);
});

// An upload has one key. Another file under it would give away what both have in common.
test('an upload only ever sends the file it was started for', async () => {
  const world = new World();
  world.encryption = { header: '', key: '' };
  world.refuse = () => new Error('offline');
  const queue = world.queue();
  queue.add([photo(1)]);
  await settle();
  queue.retry();
  await settle();
  // Taken out, and another one of the same size picked in its place.
  queue.remove(queue.getState().items[0].id);
  world.refuse = () => undefined;
  queue.add([photo(2)]);
  await settle();
  // The page was loaded again, and the first file is picked once more.
  const reloaded = world.queue();
  reloaded.add([photo(1)]);
  await settle();
  assert.deepEqual(world.sentUnder, [
    ['u-0', '1.jpg'],
    ['u-0', '1.jpg'],
    ['u-1', '2.jpg'],
    ['u-2', '1.jpg'],
  ]);
  assert.ok(![...world.saved.values()].some((v) => /u-\d/.test(v)));
});

/** A network that is gone until the test brings it back, as `withRetries` sees it. */
function withoutNetwork(world: World): () => void {
  let back: () => void = () => undefined;
  const returns = new Promise<void>((resolve) => (back = resolve));
  world.deps.withRetries = async (run, signal) => {
    await Promise.race([
      returns,
      new Promise((_, reject) => {
        const stop = () => reject(new Error('offline'));
        if (signal?.aborted) stop();
        signal?.addEventListener('abort', stop);
      }),
    ]);
    return run();
  };
  return back;
}

test('files picked without a network are still looked up before they are sent', async () => {
  const world = new World();
  const [known, fresh] = photos(2);
  world.matches = [
    { same_size: [{ image_url: '/a', md5: `md5 of ${await known.text()}` }], same_time: [] },
    { same_size: [], same_time: [] },
  ];
  const back = withoutNetwork(world);
  const queue = world.queue();
  queue.add([known, fresh]);
  queue.tag(
    queue.getState().items.map((i) => i.id),
    'sora',
    true,
  );
  queue.setCaption('運動会');
  queue.post();
  await settle();
  assert.deepEqual(names(queue), ['0.jpg', '1.jpg']);
  assert.equal(world.inits, 0);

  back();
  await settle();
  assert.equal(world.commits.length, 1, 'the one the album has is left out');
  assert.deepEqual(world.commits[0].people, ['sora']);
  assert.equal(world.commits[0].caption, '運動会');
});

test('the rest can be stopped while it waits for the network, and posted later', async () => {
  const world = new World();
  const queue = world.queue();
  queue.add(photos(2));
  await settle();
  queue.setCaption('運動会');
  const back = withoutNetwork(world);
  queue.post();
  await settle();
  assert.equal(queue.getState().posting, true);
  queue.stopPosting();
  await settle();
  assert.equal(queue.getState().posting, false);
  assert.deepEqual(
    queue.getState().items.map((i) => i.status),
    ['sent', 'sent'],
  );

  back();
  queue.post();
  await settle();
  assert.deepEqual(
    world.commits.map((c) => [c.upload_id, c.caption]),
    [
      ['u-0', '運動会'],
      ['u-1', '運動会'],
    ],
  );
});

test('taking everything back ends the waiting, for whoever logs in next', async () => {
  const world = new World();
  const back = withoutNetwork(world);
  const queue = world.queue();
  queue.add(photos(3));
  queue.post();
  await settle();
  queue.clear();
  await settle();
  back();
  queue.add([photo(9)]);
  await settle();
  assert.deepEqual(names(queue), ['9.jpg']);
  assert.equal(world.commits.length, 0);
});
