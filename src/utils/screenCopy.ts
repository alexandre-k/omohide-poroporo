import { api } from '../api/client';
import { drawScreenCopy, screenCopyOf } from './media';

export interface CopyTools {
  /** Null when there is nothing to gain or this device cannot do it. Reads the picture at once. */
  draw: (picture: HTMLImageElement) => Promise<Blob | null>;
  fromFile: (file: File) => Promise<Blob | null>;
  store: (id: string, copy: Blob) => Promise<unknown>;
}

/**
 * Makes copies of photos in the size of a screen, so that nobody has to load the whole original
 * just to look at it. Nobody waits for them and nobody hears about them: when one fails, the next
 * one who opens the photo makes it.
 */
export class ScreenCopies {
  private readonly tried = new Set<string>();
  private queue: Promise<unknown> = Promise.resolve();
  private drawing = false;

  constructor(private readonly tools: CopyTools) {}

  /** For a photo that was just posted, from the file on this device. One after the other. */
  fromFile(id: string, file: File): Promise<void> {
    this.tried.add(id);
    const made = this.queue.then(() => this.store(id, this.tools.fromFile(file)));
    this.queue = made;
    return made;
  }

  /** For an original that has just loaded from `url`. */
  async fromScreen(id: string, url: string, picture: HTMLImageElement): Promise<void> {
    // The frame may have given the element another photo meanwhile.
    const isIt = picture.complete && picture.src === new URL(url, location.href).href;
    if (!isIt || this.drawing || this.tried.has(id)) return;
    this.tried.add(id);
    this.drawing = true;
    await this.store(id, this.tools.draw(picture));
    this.drawing = false;
  }

  private async store(id: string, drawn: Promise<Blob | null>): Promise<void> {
    try {
      const copy = await drawn;
      if (copy) await this.tools.store(id, copy);
    } catch {
      // The original is there all the same.
    }
  }
}

export const screenCopies = new ScreenCopies({
  draw: drawScreenCopy,
  fromFile: screenCopyOf,
  store: api.storeScreenCopy,
});
