import { apiUrl } from '../api/client';

/** offline: the phone says so itself. unreachable: it believes to be online, but nothing answers. */
export type Trouble = 'offline' | 'unreachable';

/** A request this long without a sign of life has the connection looked at. */
const QUIET_MS = 10_000;
const PROBE_TIMEOUT_MS = 15_000;
/** Waits between looks while the connection is gone. The last one repeats. */
const LOOK_AGAIN_MS = [2_000, 4_000, 8_000, 15_000];
/** A request from before the connection was lost usually never ends by itself. */
const STALE_MS = 15_000;

interface Attempt {
  /** Ends it when it is stuck. */
  signal: AbortSignal;
  /** Something of it got through. */
  alive: () => void;
}

/**
 * Whether the album can be reached. `navigator.onLine` alone does not tell: a phone counts as
 * online with a dead Wi-Fi or one bar in a tunnel, and some computers say offline when they are
 * not. So the server is asked, but only while something is being sent.
 */
export class Connection {
  private trouble: Trouble | null = null;
  private readonly listeners = new Set<() => void>();
  /** Requests under way and those waiting to be sent. */
  private interest = 0;
  private asking?: Promise<boolean>;
  private looking = false;
  private wake: () => void = () => undefined;
  private interrupted = 0;

  constructor(private readonly probe: () => Promise<boolean> = reachesServer) {}

  getTrouble = (): Trouble | null => this.trouble;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Goes up when the connection is lost or the phone is locked. */
  get interruptions(): number {
    return this.interrupted;
  }

  /** Whether the server answers right now. */
  works(): Promise<boolean> {
    if (this.trouble) return Promise.resolve(false);
    this.asking ??= this.probe()
      .catch(() => false)
      .then((ok) => {
        // On a locked phone nothing gets through, which says nothing about the network.
        if (!ok && !document.hidden) this.lost();
        return ok;
      })
      .finally(() => {
        this.asking = undefined;
      });
    return this.asking;
  }

  /** Waits while the page is hidden or the server is out of reach. */
  async whenBack(signal?: AbortSignal): Promise<void> {
    const leave = this.join();
    try {
      while (!signal?.aborted && (document.hidden || this.trouble)) {
        await new Promise<void>((resolve) => {
          const done = () => {
            this.listeners.delete(done);
            document.removeEventListener('visibilitychange', done);
            signal?.removeEventListener('abort', done);
            resolve();
          };
          this.listeners.add(done);
          document.addEventListener('visibilitychange', done);
          signal?.addEventListener('abort', done);
        });
      }
    } finally {
      leave();
    }
  }

  /** Runs a request, notices when it goes quiet, and ends it when it hangs after a loss. */
  async during<T>(
    run: (attempt: Attempt) => Promise<T>,
    signal?: AbortSignal,
    staleMs = STALE_MS,
  ): Promise<T> {
    const leave = this.join();
    const stop = new AbortController();
    const stopToo = () => stop.abort();
    signal?.addEventListener('abort', stopToo);
    const before = this.interrupted;
    let timer: ReturnType<typeof setTimeout>;
    /** The connection is back, and this request has shown no sign of life since. */
    let suspect = false;
    let over = false;
    const wait = (ms: number) => {
      clearTimeout(timer);
      if (!over) timer = setTimeout(onQuiet, ms);
    };
    const suspectIt = () => {
      if (suspect || this.trouble || this.interrupted === before) return;
      suspect = true;
      wait(staleMs);
    };
    const onQuiet = () => {
      if (document.hidden || this.trouble) return wait(QUIET_MS);
      if (suspect) return stop.abort();
      wait(QUIET_MS);
      void this.works().then((ok) => ok && suspectIt());
    };
    const onChange = () => {
      suspect = false;
      suspectIt();
    };
    this.listeners.add(onChange);
    wait(QUIET_MS);
    try {
      return await run({
        signal: stop.signal,
        alive: () => {
          suspect = false;
          wait(QUIET_MS);
        },
      });
    } finally {
      over = true;
      clearTimeout(timer!);
      this.listeners.delete(onChange);
      signal?.removeEventListener('abort', stopToo);
      leave();
    }
  }

  private lost(): void {
    this.interrupted += 1;
    this.set(navigator.onLine === false ? 'offline' : 'unreachable');
    void this.look();
  }

  private set(trouble: Trouble | null): void {
    if (this.trouble === trouble) return;
    this.trouble = trouble;
    for (const listener of [...this.listeners]) listener();
  }

  /** Asks again and again until the server answers or nobody waits for it any more. */
  private async look(): Promise<void> {
    if (this.looking) return;
    this.looking = true;
    try {
      for (let looks = 0; this.trouble; looks++) {
        const ms = LOOK_AGAIN_MS[Math.min(looks, LOOK_AGAIN_MS.length - 1)];
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, ms);
          this.wake = () => {
            clearTimeout(timer);
            resolve();
          };
        });
        if (this.interest === 0) this.set(null);
        else if (!document.hidden) {
          const ok = await this.probe().catch(() => false);
          this.set(ok ? null : navigator.onLine === false ? 'offline' : 'unreachable');
        }
      }
    } finally {
      this.looking = false;
    }
  }

  // The browser's own events only say when to ask.

  private readonly onOffline = () => void this.works();
  private readonly onOnline = () => this.wake();
  private readonly onVisibility = () => {
    if (document.hidden) this.interrupted += 1;
    else this.wake();
  };

  private join(): () => void {
    if (this.interest++ === 0) {
      window.addEventListener('offline', this.onOffline);
      window.addEventListener('online', this.onOnline);
      document.addEventListener('visibilitychange', this.onVisibility);
    }
    return () => {
      if (--this.interest > 0) return;
      window.removeEventListener('offline', this.onOffline);
      window.removeEventListener('online', this.onOnline);
      document.removeEventListener('visibilitychange', this.onVisibility);
    };
  }
}

/** Whether the album's own server gives a sensible answer. */
async function reachesServer(): Promise<boolean> {
  const timeout = new AbortController();
  const timer = setTimeout(() => timeout.abort(), PROBE_TIMEOUT_MS);
  try {
    // Whoever asks does not matter, so the login stays out of it.
    const res = await fetch(apiUrl('/api/auth/me'), {
      cache: 'no-store',
      credentials: 'omit',
      signal: timeout.signal,
    });
    // The login page of a hotel's Wi-Fi is no answer either.
    return res.ok && typeof (await res.json()).authenticated === 'boolean';
  } finally {
    clearTimeout(timer);
  }
}

/** The one that everything on this page shares. */
export const connection = new Connection();
