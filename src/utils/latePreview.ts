import type { MomentItem } from '../types';

export interface LatePreviewTools {
  /** Opens the video a second time, out of sight. Null when that brings no picture. */
  fromFile: (url: string, signal: AbortSignal) => Promise<Blob | null>;
  /** What a video on the screen shows right now. Null when that is nothing yet. */
  fromScreen: (video: HTMLVideoElement) => Promise<Blob | null>;
  store: (id: string, preview: Blob) => Promise<MomentItem>;
}

/** The first moments of a video are often shaky or dark. */
const FROM_SECOND = 0.5;
/** A video whose picture cannot be read would be tried again several times a second. */
const MOST_TRIES = 8;

/**
 * Makes the preview for a video that was posted without one, while someone has it open: out of
 * sight first, and when the phone does not allow that, from the video as it plays.
 */
export class LatePreview {
  private readonly stopped = new AbortController();
  private readonly outOfSight = new AbortController();
  private storing = false;
  private drawing = false;
  private tries = 0;

  constructor(
    private readonly moment: MomentItem,
    private readonly tools: LatePreviewTools,
    private readonly onMade: (moment: MomentItem) => void,
    /** Nothing is making it any more. It can still come once the video plays. */
    private readonly onGivenUp: () => void,
  ) {}

  async start(): Promise<void> {
    const preview = await this.tools
      .fromFile(this.moment.mediaUrl, this.outOfSight.signal)
      .catch(() => null);
    if (this.stopped.signal.aborted || this.storing) return;
    if (preview) await this.store(preview);
    else this.onGivenUp();
  }

  /** Call this as the video plays. */
  async offer(video: HTMLVideoElement): Promise<void> {
    if (this.storing || this.drawing || this.tries >= MOST_TRIES) return;
    if (this.stopped.signal.aborted || video.currentTime < FROM_SECOND) return;
    this.drawing = true;
    this.tries += 1;
    const preview = await this.tools.fromScreen(video).catch(() => null);
    this.drawing = false;
    if (preview && !this.storing) await this.store(preview);
  }

  /** The video is closed. What is being stored already still arrives. */
  stop(): void {
    this.stopped.abort();
    this.outOfSight.abort();
  }

  private async store(preview: Blob): Promise<void> {
    this.storing = true;
    this.outOfSight.abort();
    try {
      this.onMade(await this.tools.store(this.moment.id, preview));
    } catch {
      // Whoever opens the video next tries again.
      if (!this.stopped.signal.aborted) this.onGivenUp();
    }
  }
}
