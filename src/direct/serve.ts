import { FIRST_WINDOW, LARGEST_WINDOW, openWindow, windowAt, type DirectFile, type Window } from './open';

/**
 * Answers the page's requests for photos and videos inside the device: the encrypted file comes
 * from Google Drive, its key from the album's server. Whatever goes wrong, even in the middle of a
 * video, the server takes over from there.
 *
 * Tokens, keys and what they opened are in memory only, and gone after `forget`.
 */

/** Says that this device should try. The server takes no notice of it. */
export const DIRECT = 'direct';

/** How long an answer of the server counts, so that a member who was removed soon gets no more. */
const KEEP_MS = 5 * 60_000;
/** After Drive did not give a file, it comes from the server for a while. */
const PAUSE_MS = 60_000;
/** Whoever saves a file waits for Drive to be ready with it so often. A picture to look at never waits. */
const WAITS = 2;

/** So long a part may take. One that comes slower than 200 KB in a second is better off elsewhere. */
const patience = ({ bytes }: Window) => 8000 + bytes / 200;

interface Opened {
  file: DirectFile;
  /** For saving it. */
  name: string;
}
type Answer = Partial<Opened> & { again_in?: number };

interface Known {
  opened: Promise<Opened | null>;
  until: number;
  /** The server is getting it ready, which takes this many seconds. */
  soon?: number;
}

export interface World {
  origin: string;
  fetch: (url: string | Request, init?: RequestInit) => Promise<Response>;
  now: () => number;
  wait: (ms: number) => Promise<void>;
  /** So much came from Drive without passing through the server. */
  onDirect: (bytes: number) => void;
  /** This browser reads a whole answer at once, however slowly a video plays. */
  readsAhead: boolean;
}

/** As a video a browser that reads ahead would have too much of it in memory. */
const READ_AHEAD_LIMIT = 200 * 1024 * 1024;

export class DirectMedia {
  private readonly known = new Map<string, Known>();
  private stop = new AbortController();
  private pausedUntil = 0;

  constructor(private readonly world: World) {}

  /** Null: not a request for here, the browser goes on as if this did not exist. */
  answer(request: Request): Promise<Response> | null {
    const id = momentOf(request, this.world.origin);
    return id === null ? null : this.serve(request, id);
  }

  /** After a logout, or when the server no longer knows this person. */
  forget(): void {
    this.known.clear();
    this.stop.abort();
    this.stop = new AbortController();
  }

  private async serve(request: Request, id: string): Promise<Response> {
    return (await this.direct(request, id).catch(() => null)) ?? this.world.fetch(request);
  }

  private async direct(request: Request, id: string): Promise<Response | null> {
    if (this.world.now() < this.pausedUntil) return null;
    const saves = new URL(request.url).searchParams.has('download');
    let opened = await this.open(id);
    for (let i = 0; !opened && saves && i < WAITS; i++) {
      const soon = this.known.get(id)?.soon;
      if (soon === undefined) break;
      await this.world.wait(soon * 1000);
      opened = await this.open(id);
    }
    if (!opened) return null;
    const { file, name } = opened;
    if (this.world.readsAhead && file.size > READ_AHEAD_LIMIT) return null;
    const asked = askedOf(request.headers.get('range'), file.size);
    if (!asked) return null;

    const cancelled = new AbortController();
    const signal = AbortSignal.any([this.stop.signal, cancelled.signal, request.signal]);
    const body = this.stream(id, file, asked, signal);
    // The first part is here and checked before the browser hears anything.
    const first = await body.next();
    const headers: Record<string, string> = {
      'Content-Type': file.mime_type,
      'Content-Length': String(asked.last - asked.first + 1),
      'Accept-Ranges': 'bytes',
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
      'Cross-Origin-Resource-Policy': 'same-origin',
      // Nothing in it runs, should it ever be opened as a page.
      'Content-Security-Policy': "default-src 'none'; sandbox",
    };
    if (asked.part) headers['Content-Range'] = `bytes ${asked.first}-${asked.last}/${file.size}`;
    if (saves) {
      headers['Content-Disposition'] = `attachment; filename="${name}"`;
    }
    return new Response(streamOf(first, body, () => cancelled.abort()), { status: asked.part ? 206 : 200, headers });
  }

  /** What opens the file, null when it comes from the server for now. */
  private open(id: string): Promise<Opened | null> {
    const known = this.known.get(id);
    if (known && this.world.now() < known.until) return known.opened;
    // Meanwhile it counts for everybody who asks.
    const entry: Known = { opened: Promise.resolve(null), until: Infinity };
    entry.opened = this.askServer(id).then(
      ({ opened, seconds }) => {
        entry.until = this.world.now() + Math.min(seconds * 1000, KEEP_MS);
        if (!opened && seconds <= 10) entry.soon = seconds;
        return opened;
      },
      () => {
        entry.until = 0;
        return null;
      },
    );
    this.known.set(id, entry);
    return entry.opened;
  }

  private async askServer(id: string): Promise<{ opened: Opened | null; seconds: number }> {
    const { signal } = this.stop;
    const res = await this.world.fetch(`/api/media/${id}/direct`, {
      credentials: 'same-origin',
      cache: 'no-store',
      signal,
    });
    if (res.status === 401 || res.status === 403) this.forget();
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const { file, name, again_in } = (await res.json()) as Answer;
    signal.throwIfAborted();
    if (!file || !name) return { opened: null, seconds: again_in ?? 60 };
    // Never with a token that ends on the way.
    return { opened: { file, name }, seconds: file.expires_in - 60 };
  }

  /** The bytes that were asked for, in parts. From the server once Drive fails. */
  private async *stream(
    id: string,
    file: DirectFile,
    { first, last }: Asked,
    signal: AbortSignal,
  ): AsyncGenerator<Uint8Array, void> {
    let at = first;
    let current: DirectFile | undefined = file;
    for (let most = FIRST_WINDOW; at <= last; most = Math.min(most * 2, LARGEST_WINDOW)) {
      let content: Uint8Array;
      try {
        if (!current) throw new Error('not from Drive any more');
        content = await this.read(current, at, last, most, signal);
      } catch (err) {
        if (signal.aborted) throw err;
        this.known.set(id, {
          opened: Promise.resolve(null),
          until: this.world.now() + PAUSE_MS,
        });
        // Nothing was sent yet, so the usual way can answer from the start.
        if (at === first) throw err;
        yield* this.fromServer(id, at, last, signal);
        return;
      }
      at += content.length;
      yield content;
      // Not even a new key after `forget`.
      signal.throwIfAborted();
      // A long video outlives its token, and may outlive the permission to see it.
      if (at <= last) current = (await this.open(id))?.file;
    }
  }

  private async read(
    file: DirectFile,
    at: number,
    last: number,
    most: number,
    signal: AbortSignal,
  ): Promise<Uint8Array> {
    const part = windowAt(file, at, last, most);
    const res = await this.world
      .fetch(file.url, {
        headers: { Authorization: `Bearer ${file.token}`, Range: part.range },
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        redirect: 'error',
        cache: 'no-store',
        signal: AbortSignal.any([signal, AbortSignal.timeout(patience(part))]),
      })
      .catch((err: unknown) => {
        // This network may not let Google Drive through at all.
        if (!signal.aborted) this.pausedUntil = this.world.now() + PAUSE_MS;
        throw err;
      });
    if (res.status !== 206) {
      void res.body?.cancel();
      throw new Error(`HTTP ${res.status}`);
    }
    const sealed = new Uint8Array(await res.arrayBuffer());
    const { offset, content } = openWindow(file, part, sealed);
    this.world.onDirect(sealed.length);
    return content.subarray(at - offset, last + 1 - offset);
  }

  private async *fromServer(
    id: string,
    first: number,
    last: number,
    signal: AbortSignal,
  ): AsyncGenerator<Uint8Array, void> {
    const res = await this.world.fetch(`/api/media/${id}`, {
      headers: { Range: `bytes=${first}-${last}` },
      credentials: 'same-origin',
      signal,
    });
    if (res.status !== 206 || !res.body) throw new Error(`HTTP ${res.status}`);
    const reader = res.body.getReader();
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) return;
        yield value;
      }
    } finally {
      void reader.cancel().catch(() => undefined);
    }
  }
}

/** Only for the family's own pages: what a shared link shows always comes from the server. */
function momentOf(request: Request, origin: string): string | null {
  if (request.method !== 'GET') return null;
  const url = new URL(request.url);
  if (url.origin !== origin || !url.searchParams.has(DIRECT)) return null;
  if (url.searchParams.has('share') || url.searchParams.has('variant')) return null;
  return /^\/api\/media\/([\w-]+)$/.exec(url.pathname)?.[1] ?? null;
}

interface Asked {
  first: number;
  /** Belongs to it. */
  last: number;
  part: boolean;
}

/** Null: something unusual, which the server answers. */
export function askedOf(range: string | null, size: number): Asked | null {
  if (range === null) return { first: 0, last: size - 1, part: false };
  const [, from, to] = /^bytes=(\d*)-(\d*)$/.exec(range.trim()) ?? [];
  if (!from && !to) return null;
  const first = from ? Number(from) : Math.max(0, size - Number(to));
  const last = from && to ? Math.min(Number(to), size - 1) : size - 1;
  return first <= last ? { first, last, part: true } : null;
}

/** Asks for the next part only when the browser wants more. */
function streamOf(
  first: IteratorResult<Uint8Array, void>,
  rest: AsyncGenerator<Uint8Array, void>,
  onCancel: () => void,
): ReadableStream<Uint8Array> {
  let next: IteratorResult<Uint8Array, void> | null = first;
  return new ReadableStream<Uint8Array>(
    {
      async pull(controller) {
        const { done, value } = next ?? (await rest.next());
        next = null;
        if (done) controller.close();
        else controller.enqueue(value);
      },
      cancel() {
        onCancel();
        void rest.return().catch(() => undefined);
      },
    },
    { highWaterMark: 0 },
  );
}
