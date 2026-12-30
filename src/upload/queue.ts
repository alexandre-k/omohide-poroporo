import type { DuplicateMatches, InitUploadResponse, api, uploadBlobWithProgress } from '../api/client';
import type { MediaType, MemberId, MomentItem } from '../types';
import type { PreparedThumbnail } from '../utils/media';
import type { md5 } from './md5';
import type { sendFile, isFinal, withRetries } from './sendFile';
import type { TakenAt } from './takenAt';

/** The most files at once. The server announces at most as many together. */
export const MAX_BATCH = 100;
/** Files sent at the same time: enough to fill the waits between small photos. */
const PARALLEL = 2;
/** After this many files in a row that could not be sent, the rest is not tried. */
const MAX_FAILED_IN_A_ROW = 3;
/** Looking for duplicates must not keep the files waiting for long. */
const CHECK_TIMEOUT_MS = 20_000;
const DEFAULT_CAPTION = '新しい思い出を追加しました。';
/** How long the end of a batch waits for its notification before it shows. */
const ANNOUNCE_WAIT_MS = 5_000;
const UNANNOUNCED_KEY = 'omohide:unannounced';
const ANNOUNCE_WITHIN_MS = 24 * 3600 * 1000;

export type ItemStatus = 'checking' | 'waiting' | 'sending' | 'sent' | 'posting' | 'failed';

export interface UploadItem {
  id: string;
  file: File;
  type: MediaType;
  status: ItemStatus;
  sentBytes: number;
  /** A small picture. Undefined while it is being made, null when there is none. */
  previewUrl?: string | null;
  durationSec?: number;
  takenAt?: TakenAt;
  people: MemberId[];
  /** Empty: the shared comment. */
  caption: string;
  /** Posts from the same second. A phone changes a video when it is picked, so it can be one. */
  similar: Array<{ imageUrl: string; durationSec: number | null }>;
  error?: string;
}

/** A file left out because the album, or this batch, has the very same one. */
export interface SkippedFile {
  id: string;
  file: File;
  /** The one in the album. Null when the file was picked twice. */
  imageUrl: string | null;
}

export interface BatchResult {
  photos: number;
  videos: number;
  /** told: one notification went out. later: it could not be sent yet. */
  notification: 'told' | 'later' | 'off' | 'earlier';
}

export interface QueueState {
  items: UploadItem[];
  caption: string;
  notify: boolean;
  /** Post was pressed: whatever has been sent is posted. */
  posting: boolean;
  postedCount: number;
  /** What happened to the files picked last, when not all were taken. */
  pickNotice: string | null;
  skipped: SkippedFile[];
  result: BatchResult | null;
}

/** What the queue needs from the browser and the server, so that tests can stand in for them. */
export interface QueueDeps {
  api: Pick<typeof api, 'findDuplicates' | 'initUpload' | 'commitMoment' | 'announceMoments'>;
  sendFile: typeof sendFile;
  withRetries: typeof withRetries;
  isFinal: typeof isFinal;
  uploadBlob: typeof uploadBlobWithProgress;
  createThumbnail: (file: File) => Promise<PreparedThumbnail>;
  thumbnailMimeType: () => string;
  readTakenAt: (file: File) => Promise<TakenAt>;
  /** A smaller copy to look at, after the photo is posted. Nothing waits for it. */
  makeScreenCopy: (momentId: string, file: File) => Promise<void>;
  md5: typeof md5;
  storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
}

/** The parts of an upload that nobody sees. */
interface Job {
  stop: AbortController;
  takenAt: Promise<TakenAt>;
  prepared: Promise<Blob | null>;
  init?: InitUploadResponse;
  /** Set when the file was encrypted. */
  md5?: string;
  fileStored: boolean;
  thumbStored: boolean;
  /** The family heard about this batch already, so a late file does not send another message. */
  quiet: boolean;
}

interface Unannounced {
  ids: string[];
  at: number;
}

const EMPTY: QueueState = {
  items: [],
  caption: '',
  notify: true,
  posting: false,
  postedCount: 0,
  pickNotice: null,
  skipped: [],
  result: null,
};

const same = (a: File, b: File) =>
  a.name === b.name && a.size === b.size && a.lastModified === b.lastModified;

/** The post that may be the same as this file, once its length is known too. */
export function similarPost(item: UploadItem): UploadItem['similar'][number] | undefined {
  return item.similar.find(
    ({ durationSec }) =>
      durationSec === null ||
      item.durationSec === undefined ||
      Math.abs(durationSec - item.durationSec) <= 1,
  );
}

/**
 * Files on their way into the album. They are sent as soon as they are picked, so that choosing
 * who is in them costs no extra time, and posted once the person says so. Lives outside the
 * screen: looking at the timeline meanwhile stops nothing.
 */
export class UploadQueue {
  onPosted: (moment: MomentItem) => void = () => undefined;
  onFinished: (result: BatchResult) => void = () => undefined;

  private state = EMPTY;
  private readonly listeners = new Set<() => void>();
  private readonly jobs = new Map<string, Job>();
  private readonly md5s = new WeakMap<File, Promise<string>>();
  private reading: Promise<unknown> = Promise.resolve();
  private preparing: Promise<unknown> = Promise.resolve();
  private nextId = 0;
  private sending = 0;
  private committing = false;
  private stopRequested = false;
  private failedInARow = 0;
  private lastError: unknown;
  /** Ends the waiting for an answer about duplicates once nothing is picked any more. */
  private checks = new AbortController();
  /** Ends the waiting for the next post, but not a post that is under way. */
  private untilPosted = new AbortController();
  /** Ends what still goes on for the person who is logging out. */
  private visit = new AbortController();
  private posted: Array<{ id: string; type: MediaType; quiet: boolean }> = [];

  constructor(private readonly deps: QueueDeps) {}

  getState = (): QueueState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  add(files: File[]): void {
    if (this.state.posting) return;
    const usable = files.filter((f) => !f.type || /^(image|video)\//.test(f.type));
    const fresh: File[] = [];
    for (const file of usable) {
      const known = [...this.state.items.map((item) => item.file), ...fresh];
      if (!known.some((other) => same(file, other))) fresh.push(file);
    }
    const taken = fresh.slice(0, MAX_BATCH - this.state.items.length);

    const notices: string[] = [];
    if (taken.length < fresh.length) {
      notices.push(
        `一度に追加できるのは${MAX_BATCH}件までです。${fresh.length - taken.length}件は追加していません。投稿したあとで、もう一度選んでください。`,
      );
    }
    if (fresh.length < usable.length) {
      notices.push(`すでに選んである${usable.length - fresh.length}件は、追加していません。`);
    }
    if (usable.length < files.length) {
      notices.push(`写真でも動画でもない${files.length - usable.length}件は、追加していません。`);
    }

    this.failedInARow = 0;
    const items = taken.map((file) => this.newItem(file, 'checking'));
    this.set({
      items: [...this.state.items, ...items],
      // Picked again: it is looked at again.
      skipped: this.state.skipped.filter((s) => !taken.some((file) => same(file, s.file))),
      pickNotice: notices.join('') || null,
      result: null,
    });
    void this.check(items);
  }

  /** Adds a file although the album has it. */
  addAnyway(id: string): void {
    const skipped = this.state.skipped.find((s) => s.id === id);
    if (!skipped || this.state.posting || this.state.items.length >= MAX_BATCH) return;
    this.failedInARow = 0;
    this.set({
      items: [...this.state.items, this.newItem(skipped.file, 'waiting')],
      skipped: this.state.skipped.filter((s) => s.id !== id),
      result: null,
    });
    this.run();
  }

  dismissSkipped(): void {
    this.set({ skipped: [] });
  }

  remove(id: string): void {
    if (this.state.posting) return;
    this.drop(id);
  }

  /** Forgets everything, for another person on the same phone. */
  clear(): void {
    for (const item of this.state.items) this.drop(item.id);
    this.posted = [];
    this.untilPosted.abort();
    this.visit.abort();
    this.visit = new AbortController();
    this.set(EMPTY);
  }

  tag(ids: string[], person: MemberId, on: boolean): void {
    this.edit(ids, (item) => ({
      people: on
        ? [...item.people.filter((p) => p !== person), person]
        : item.people.filter((p) => p !== person),
    }));
  }

  setItemCaption(id: string, caption: string): void {
    this.edit([id], () => ({ caption }));
  }

  setCaption(caption: string): void {
    this.set({ caption });
  }

  setNotify(notify: boolean): void {
    this.set({ notify });
  }

  dismissResult(): void {
    this.set({ result: null });
  }

  /** Tries the files again that could not be sent. */
  retry(): void {
    this.failedInARow = 0;
    this.edit(this.idsWith('failed'), () => ({ status: 'waiting', error: undefined }));
    this.run();
  }

  /** Posts every file, those still on their way as soon as they arrive. */
  post(): void {
    if (this.state.posting || this.state.items.length === 0) return;
    this.posted = [];
    this.untilPosted = new AbortController();
    this.set({ posting: true, postedCount: 0, result: null, pickNotice: null });
    this.retry();
  }

  /** What is posted stays posted; the rest waits. */
  stopPosting(): void {
    if (!this.state.posting) return;
    this.stopRequested = true;
    this.untilPosted.abort();
    void this.commit();
  }

  /** Sends the notification of a batch whose page was closed before it could. */
  async announceLeftOver(): Promise<void> {
    for (const batch of this.unannounced()) {
      if (Date.now() - batch.at > ANNOUNCE_WITHIN_MS) this.forgetUnannounced(batch.ids[0]);
      else await this.announce(batch.ids);
    }
  }

  private newItem(file: File, status: ItemStatus): UploadItem {
    const id = `file-${this.nextId++}`;
    // One after the other: a phone runs out of memory when it opens many big photos at once.
    const takenAt = this.reading.then(() => this.deps.readTakenAt(file));
    this.reading = takenAt.catch(() => undefined);
    const prepared = this.preparing.then(() => this.prepare(id, file));
    this.preparing = prepared.catch(() => undefined);
    this.jobs.set(id, {
      stop: new AbortController(),
      takenAt,
      prepared,
      fileStored: false,
      thumbStored: false,
      quiet: false,
    });
    void takenAt.then((at) => this.update(id, { takenAt: at }));
    return {
      id,
      file,
      type: file.type.startsWith('video/') ? 'video' : 'photo',
      status,
      sentBytes: 0,
      people: [],
      caption: '',
      similar: [],
    };
  }

  /** Leaves out what is there already, byte for byte, and marks what may be. */
  private async check(items: UploadItem[]): Promise<void> {
    const matches = await this.matches(items);
    const suspects: Array<{ id: string; stored: DuplicateMatches['same_size'] }> = [];
    const clear: string[] = [];
    const similar = new Map<string, UploadItem['similar']>();
    for (const [i, { id, file }] of items.entries()) {
      const { same_size: stored = [], same_time = [] } = matches[i] ?? {};
      similar.set(
        id,
        same_time.map((s) => ({ imageUrl: s.image_url, durationSec: s.duration_sec })),
      );
      // Another size is another file, without reading it.
      const twins = this.state.items.some((other) => other.id !== id && other.file.size === file.size);
      if (stored.length > 0 || twins) suspects.push({ id, stored });
      else clear.push(id);
    }
    this.edit([...similar.keys()], ({ id }) => ({ similar: similar.get(id) }));
    this.edit(clear, () => ({ status: 'waiting' }));
    this.run();

    for (const { id, stored } of suspects) {
      const twin = await this.twinOf(id, stored);
      const item = this.state.items.find((i) => i.id === id);
      if (!item) continue;
      if (twin) {
        this.drop(id);
        this.set({ skipped: [...this.state.skipped, { id, file: item.file, ...twin }] });
      } else {
        this.update(id, { status: 'waiting' });
        this.run();
      }
    }
    // A batch of nothing but duplicates ends here.
    this.run();
  }

  /** The very same file in the album, or picked before this one. */
  private async twinOf(
    id: string,
    stored: DuplicateMatches['same_size'],
  ): Promise<Pick<SkippedFile, 'imageUrl'> | undefined> {
    const signal = this.jobs.get(id)?.stop.signal;
    const at = this.state.items.findIndex((item) => item.id === id);
    if (at < 0) return undefined;
    const { file } = this.state.items[at];
    const earlier = this.state.items.slice(0, at).filter((i) => i.file.size === file.size);
    try {
      const own = await this.md5Of(file, signal);
      const inAlbum = stored.find((s) => s.md5 === own);
      if (inAlbum) return { imageUrl: inAlbum.image_url };
      for (const other of earlier) {
        if ((await this.md5Of(other.file, signal)) === own) return { imageUrl: null };
      }
    } catch {
      // Unreadable, or taken out meanwhile. Sending it will tell.
    }
    return undefined;
  }

  private md5Of(file: File, signal?: AbortSignal): Promise<string> {
    const known = this.md5s.get(file) ?? this.deps.md5(file, signal);
    this.md5s.set(file, known);
    return known;
  }

  private async matches(items: UploadItem[]): Promise<DuplicateMatches[]> {
    try {
      const picked = await Promise.all(
        items.map(async ({ id, file, type }) => {
          const taken = await this.jobs.get(id)?.takenAt;
          return {
            size_bytes: file.size,
            media_type: type,
            captured_at: taken?.source === 'camera' ? taken.at : undefined,
          };
        }),
      );
      const ask = () => {
        const tooLate = new Promise<never>((_, reject) => {
          setTimeout(() => reject(new Error('too late')), CHECK_TIMEOUT_MS);
        });
        return Promise.race([this.deps.api.findDuplicates(picked), tooLate]);
      };
      // Without a connection nothing can be sent either, so it costs no time to wait for one.
      return (await this.deps.withRetries(ask, this.checks.signal, 0)) ?? [];
    } catch {
      // Without an answer everything is taken: a photo twice is better than one missing.
      return [];
    }
  }

  private run(): void {
    if (this.failedInARow >= MAX_FAILED_IN_A_ROW) {
      for (const id of this.idsWith('waiting')) this.fail(id, this.lastError);
    }
    while (this.sending < PARALLEL) {
      const next = this.state.items.find((item) => item.status === 'waiting');
      if (!next) break;
      this.sending += 1;
      this.update(next.id, { status: 'sending' });
      void this.send(next.id).finally(() => {
        this.sending -= 1;
        this.run();
      });
    }
    void this.commit();
  }

  private async prepare(id: string, file: File): Promise<Blob | null> {
    if (!this.jobs.has(id)) return null;
    const { blob, durationSec } = await this.deps.createThumbnail(file);
    if (!this.jobs.has(id)) return null;
    this.update(id, { durationSec, previewUrl: blob && URL.createObjectURL(blob) });
    return blob;
  }

  private async send(id: string): Promise<void> {
    const job = this.jobs.get(id);
    const item = this.state.items.find((i) => i.id === id);
    if (!job || !item) return;
    const { file } = item;
    const { signal } = job.stop;
    const mimeType = file.type || 'application/octet-stream';
    const { api: server, sendFile, withRetries, isFinal, uploadBlob } = this.deps;

    try {
      const again = job.init !== undefined;
      // A presigned address expires, and sending to a new one only overwrites the same object.
      if (!job.init || (job.init.media.mode === 'presigned_put' && !job.fileStored)) {
        job.init = await withRetries(
          () =>
            server.initUpload({
              mime_type: mimeType,
              thumb_mime_type: this.deps.thumbnailMimeType(),
              media_type: item.type,
              size_bytes: file.size,
              can_encrypt: true,
            }),
          signal,
        );
      }
      const { init } = job;
      // Meanwhile, so that it costs no extra time. Without it only duplicates go unnoticed.
      const md5 = init.media.encryption && this.md5Of(file, signal).catch(() => undefined);
      if (!job.fileStored) {
        const progress = (sentBytes: number) => this.update(id, { sentBytes });
        await sendFile(init, file, mimeType, progress, signal, again);
        job.fileStored = true;
      }
      job.md5 = await md5;
      await job.takenAt;
      const thumb = await job.prepared;
      if (thumb && init.thumb && !job.thumbStored) {
        await withRetries(
          (attempt = signal) =>
            uploadBlob(init.thumb!, thumb, thumb.type, undefined, { signal: attempt }),
          signal,
        );
        job.thumbStored = true;
      }
      this.failedInARow = 0;
      this.update(id, { status: 'sent', sentBytes: file.size });
    } catch (err) {
      if (signal.aborted) return;
      if (isFinal(err)) this.startOver(job);
      this.fail(id, err);
      this.failedInARow += 1;
      this.lastError = err;
    }
  }

  /** Posts what has been sent, one by one, and ends the batch when nothing is left to wait for. */
  private async commit(): Promise<void> {
    if (this.committing || !this.state.posting) return;
    this.committing = true;
    try {
      while (this.state.posting) {
        const item = this.state.items.find((i) => i.status === 'sent');
        if (this.stopRequested) {
          await this.finish();
        } else if (item) {
          await this.commitOne(item);
        } else if (this.state.items.some((i) => ['checking', 'waiting', 'sending'].includes(i.status))) {
          return;
        } else {
          await this.finish();
        }
      }
    } finally {
      this.committing = false;
    }
  }

  private async commitOne(item: UploadItem): Promise<void> {
    const job = this.jobs.get(item.id);
    if (!job?.init) return;
    const { signal } = this.untilPosted;
    this.update(item.id, { status: 'posting' });
    try {
      const { init } = job;
      const moment = await this.deps.withRetries(
        () =>
          this.deps.api.commitMoment({
            upload_id: init.upload_id,
            duration_sec: item.durationSec,
            has_thumb: job.thumbStored,
            people: item.people,
            caption: item.caption.trim() || this.state.caption.trim() || DEFAULT_CAPTION,
            captured_at: item.takenAt?.at,
            md5: job.md5,
            date_is_guess: item.takenAt?.source !== 'camera',
            // The whole batch is announced at the end.
            notify_subscribers: false,
          }),
        signal,
      );
      this.posted.push({ id: moment.id, type: item.type, quiet: job.quiet });
      this.rememberUnannounced();
      this.drop(item.id);
      this.set({ postedCount: this.state.postedCount + 1 });
      this.onPosted(moment);
      if (item.type === 'photo') void this.deps.makeScreenCopy(moment.id, item.file);
    } catch (err) {
      if (this.deps.isFinal(err)) this.startOver(job);
      // Stopped while it waited for the network. It is sent, and posting it later goes on from here.
      else if (signal.aborted) return this.update(item.id, { status: 'sent' });
      this.fail(item.id, err);
    }
  }

  private async finish(): Promise<void> {
    const { posted } = this;
    const news = posted.filter((p) => !p.quiet).map((p) => p.id);
    this.posted = [];
    this.stopRequested = false;
    this.set({ posting: false });
    if (posted.length === 0) return;

    for (const job of this.jobs.values()) job.quiet ||= this.state.notify && news.length > 0;
    let notification: BatchResult['notification'] = 'off';
    let told: Promise<boolean> | undefined;
    if (this.state.notify && news.length > 0) {
      told = this.announce(news);
      const soon = new Promise<false>((resolve) => {
        setTimeout(() => resolve(false), ANNOUNCE_WAIT_MS);
      });
      notification = (await Promise.race([told, soon])) ? 'told' : 'later';
    } else if (this.state.notify) {
      notification = 'earlier';
    }
    const videos = posted.filter((p) => p.type === 'video').length;
    const result = { photos: posted.length - videos, videos, notification };
    this.set({ result, skipped: [], postedCount: 0, ...(this.state.items.length === 0 && { caption: '' }) });
    this.onFinished(result);
    if (notification !== 'later') return;
    // Not waited for: the next batch can be posted meanwhile.
    void told?.then((ok) => {
      if (ok && this.state.result === result) {
        this.set({ result: { ...result, notification: 'told' } });
      }
    });
  }

  private async announce(ids: string[]): Promise<boolean> {
    try {
      await this.deps.withRetries(() => this.deps.api.announceMoments(ids), this.visit.signal);
    } catch (err) {
      if (!this.deps.isFinal(err)) return false;
    }
    this.forgetUnannounced(ids[0]);
    return true;
  }

  // A batch is known by its first photo: that is the one the notification shows.

  private unannounced(): Unannounced[] {
    try {
      const saved: unknown = JSON.parse(this.deps.storage.getItem(UNANNOUNCED_KEY) ?? '[]');
      return Array.isArray(saved) ? (saved as Unannounced[]) : [];
    } catch {
      return [];
    }
  }

  private rememberUnannounced(): void {
    const ids = this.posted.filter((p) => !p.quiet).map((p) => p.id);
    if (!this.state.notify || ids.length === 0) return;
    const others = this.unannounced().filter((batch) => batch.ids[0] !== ids[0]);
    this.saveUnannounced([...others, { ids, at: Date.now() }]);
  }

  private forgetUnannounced(firstId: string): void {
    this.saveUnannounced(this.unannounced().filter((batch) => batch.ids[0] !== firstId));
  }

  private saveUnannounced(batches: Unannounced[]): void {
    try {
      if (batches.length === 0) this.deps.storage.removeItem(UNANNOUNCED_KEY);
      else this.deps.storage.setItem(UNANNOUNCED_KEY, JSON.stringify(batches));
    } catch {
      // Private browsing: then only a page that stays open announces its posts.
    }
  }

  private startOver(job: Job): void {
    job.init = undefined;
    job.fileStored = false;
    job.thumbStored = false;
  }

  private fail(id: string, err: unknown): void {
    this.update(id, {
      status: 'failed',
      error: err instanceof Error ? err.message : '送れませんでした。もう一度お試しください。',
    });
  }

  private drop(id: string): void {
    this.jobs.get(id)?.stop.abort();
    this.jobs.delete(id);
    const item = this.state.items.find((i) => i.id === id);
    if (item?.previewUrl) URL.revokeObjectURL(item.previewUrl);
    this.set({ items: this.state.items.filter((i) => i.id !== id) });
    if (this.state.items.length > 0) return;
    this.checks.abort();
    this.checks = new AbortController();
  }

  private idsWith(status: ItemStatus): string[] {
    return this.state.items.filter((i) => i.status === status).map((i) => i.id);
  }

  private update(id: string, change: Partial<UploadItem>): void {
    this.edit([id], () => change);
  }

  private edit(ids: string[], change: (item: UploadItem) => Partial<UploadItem>): void {
    const wanted = new Set(ids);
    this.set({
      items: this.state.items.map((item) =>
        wanted.has(item.id) ? { ...item, ...change(item) } : item,
      ),
    });
  }

  private set(change: Partial<QueueState>): void {
    this.state = { ...this.state, ...change };
    for (const listener of this.listeners) listener();
  }
}
