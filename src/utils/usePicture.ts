import { useEffect, useState } from 'react';
import { allowReading, isBlank } from './media';

/** blank: it loaded, and is nothing but black. */
export type PictureState = 'loading' | 'ready' | 'blank' | 'failed';

/** How a preview is doing that a `<video>` shows as its poster: that tells nobody. */
export function usePicture(url: string | null): PictureState {
  const [known, setKnown] = useState<{ url: string; state: PictureState } | null>(null);

  useEffect(() => {
    if (url === null) return;
    const image = new Image();
    allowReading(image, url);
    image.onload = () => setKnown({ url, state: looksBlank(image) ? 'blank' : 'ready' });
    image.onerror = () => setKnown({ url, state: 'failed' });
    image.src = url;
    return () => {
      image.onload = image.onerror = null;
    };
  }, [url]);

  if (url === null) return 'failed';
  return known?.url === url ? known.state : 'loading';
}

function looksBlank(image: HTMLImageElement): boolean {
  try {
    return isBlank(image);
  } catch {
    // The browser keeps the picture to itself. It is shown all the same.
    return false;
  }
}
