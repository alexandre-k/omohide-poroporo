import type { Step } from './player';

/** What a finger moves: the picture on the screen and, beside it, the one it pulls in. */
export interface SwipeTarget {
  /** The slide on the screen. */
  current: () => HTMLElement;
  /** Gets the neighbour ready and returns its slide, or null when there is no other. */
  bringUp: (step: Step) => HTMLElement | null;
  /** The neighbour is the one on the screen now. */
  go: (step: Step) => void;
  /** The picture came back. */
  letGo: () => void;
}

/** Below this a finger that only meant to tap would move the picture. */
const START_PX = 12;
/** Let go beyond this share of the width, the picture changes; before it, it comes back. */
const FAR_ENOUGH = 0.18;
/** A short, quick flick changes it too. */
const FLICK_PX_PER_MS = 0.4;
/** Must match the transition of `[data-swipe="sliding"]` in the stylesheet. */
const SLIDE_MS = 280;

/**
 * The picture follows the finger with its neighbour beside it. The slides are moved directly,
 * since going through React for every move is too slow for an old tablet. They are marked with an
 * attribute, because React writes their classes anew whenever the picture changes.
 */
export class Swipe {
  private from: { id: number; x: number; y: number; at: number } | null = null;
  private moving = false;
  private step: Step = 1;
  private neighbour: HTMLElement | null = null;
  private settling: { timer: ReturnType<typeof setTimeout>; slides: HTMLElement[] } | null = null;
  /** The click that the browser sends after a swipe is not a tap. */
  private swiped = false;

  constructor(
    private readonly stage: HTMLElement,
    private readonly target: SwipeTarget,
  ) {}

  down(event: PointerEvent): void {
    if (!event.isPrimary || event.button !== 0) {
      // A second finger zooms.
      this.cancel();
      return;
    }
    this.swiped = false;
    this.from = { id: event.pointerId, x: event.clientX, y: event.clientY, at: event.timeStamp };
  }

  move(event: PointerEvent): void {
    if (!this.from || event.pointerId !== this.from.id) return;
    const dx = event.clientX - this.from.x;
    if (!this.moving) {
      const dy = event.clientY - this.from.y;
      if (Math.abs(dx) < START_PX && Math.abs(dy) < START_PX) return;
      if (Math.abs(dy) > Math.abs(dx)) {
        this.from = null;
        return;
      }
      this.settle();
      this.moving = true;
      this.swiped = true;
      this.stage.setPointerCapture?.(event.pointerId);
      this.pull(dx < 0 ? 1 : -1);
    }
    const step = dx < 0 ? 1 : -1;
    if (dx !== 0 && step !== this.step) this.pull(step);
    // With nothing beside it, the picture gives way only a little.
    place(this.target.current(), this.neighbour ? dx : dx / 4);
    if (this.neighbour) place(this.neighbour, dx + this.step * this.width());
  }

  up(event: PointerEvent): void {
    if (!this.from || event.pointerId !== this.from.id) return;
    const dx = event.clientX - this.from.x;
    const speed = Math.abs(dx) / Math.max(1, event.timeStamp - this.from.at);
    this.from = null;
    if (!this.moving) return;
    this.finish(Math.abs(dx) > this.width() * FAR_ENOUGH || speed > FLICK_PX_PER_MS);
  }

  cancel(): void {
    this.from = null;
    if (this.moving) this.finish(false);
  }

  /** True once for the click at the end of a swipe. */
  tookClick(): boolean {
    const { swiped } = this;
    this.swiped = false;
    return swiped;
  }

  /** Puts everything where it belongs at once. */
  settle(): void {
    if (!this.settling) return;
    clearTimeout(this.settling.timer);
    this.reset(this.settling.slides);
    this.settling = null;
  }

  private pull(step: Step): void {
    if (this.neighbour) this.reset([this.neighbour]);
    this.step = step;
    this.neighbour = this.target.bringUp(step);
    // Both follow the finger without a delay, and neither fades.
    this.target.current().dataset.swipe = 'held';
    if (this.neighbour) this.neighbour.dataset.swipe = 'held';
  }

  private finish(change: boolean): void {
    this.moving = false;
    const current = this.target.current();
    const { neighbour, step } = this;
    this.neighbour = null;
    const slides = neighbour ? [current, neighbour] : [current];
    for (const slide of slides) slide.dataset.swipe = 'sliding';
    if (change && neighbour) {
      place(current, -step * this.width());
      place(neighbour, 0);
      this.target.go(step);
    } else {
      place(current, 0);
      if (neighbour) place(neighbour, step * this.width());
      this.target.letGo();
    }
    this.settling = {
      slides,
      timer: setTimeout(() => this.settle(), SLIDE_MS),
    };
  }

  private reset(slides: HTMLElement[]): void {
    for (const slide of slides) {
      // Without this the one that left would flash up again and fade.
      slide.style.transition = 'none';
      slide.style.transform = '';
      delete slide.dataset.swipe;
      void slide.offsetWidth;
      slide.style.transition = '';
    }
  }

  private width(): number {
    return this.stage.clientWidth;
  }
}

function place(slide: HTMLElement, x: number): void {
  slide.style.transform = `translateX(${x}px)`;
}
