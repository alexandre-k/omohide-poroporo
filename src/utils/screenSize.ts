/** How long the longer side of a copy is, in pixels. */
export const COPY_EDGE = 2048;

/**
 * Whether a photo that fills this screen needs more than the copy has. Most screens do not: what
 * counts is how large a photo gets on them, and most photos are 4:3.
 */
export function needsOriginal(
  { width, height }: Pick<Screen, 'width' | 'height'> = window.screen,
  ratio = window.devicePixelRatio || 1,
): boolean {
  const long = Math.max(width, height) * ratio;
  const short = Math.min(width, height) * ratio;
  return Math.min(long, (short * 4) / 3) > COPY_EDGE * 1.25;
}
