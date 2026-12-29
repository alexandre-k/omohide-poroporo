import type { Box } from './pdf';

// All sizes are millimetres on an A4 page.
export const PAGE = { w: 210, h: 297 };
/** Wide enough for home printers, and nothing needs to be cut at a print shop. */
export const MARGIN = 16;
export const CONTENT: Box = { x: MARGIN, y: 22, w: PAGE.w - 2 * MARGIN, h: 259 };
/** Two moments share a page. */
export const HALF_HEIGHT = 125;
const STRIP = 25;
const GAP = 3;
const TEXT_GAP = 6;
export const QR_SIZE = 20;
const MONTH_HEADING = 28;
/** Below this a picture looks soft in print, so it is shown smaller instead. */
const MIN_DPI = 150;

export interface Size {
  w: number;
  h: number;
}

/** What the layout needs to know of one photo, or of the stills taken from one video. */
export interface Pictures {
  /** Pixels of each picture; they all have the same shape. */
  size: Size;
  count: number;
  /** The one to show large. */
  main: number;
  isVideo: boolean;
}

export interface Placement {
  pictures: Array<{ index: number; box: Box }>;
  text: Box;
  qr?: Box;
}

const widthAtMinDpi = (pixels: number) => (pixels / MIN_DPI) * 25.4;

/** `stripStills` says how many small stills may stand beside the text: fewer leave it more room. */
export function placeHalf(
  area: Box,
  { size, count, main, isVideo }: Pictures,
  { flip, stripStills = 2 }: { flip: boolean; stripStills?: number },
): Placement {
  const ratio = size.w / size.h;
  const others = Array.from({ length: count }, (_, i) => i).filter((i) => i !== main);
  const height = HALF_HEIGHT - STRIP - GAP;
  const sharpAt = (box: Size) => size.w >= (Math.max(box.w, box.h * ratio) / 25.4) * MIN_DPI;
  const below = area.y + height + GAP;

  if (isVideo && ratio < 1 && count > 1) {
    // Upright video: a row of stills in the order they happened.
    const w = Math.min((area.w - GAP * (count - 1)) / count, height * ratio * 1.1);
    if (sharpAt({ w, h: height })) {
      return {
        ...strip(area, below, [], ratio, isVideo),
        pictures: Array.from({ length: count }, (_, index) => ({
          index,
          box: { x: area.x + index * (w + GAP), y: area.y, w, h: height },
        })),
      };
    }
  }
  if (isVideo && ratio >= 1 && count > 1) {
    const w = height * ratio;
    const beside = area.w - w - GAP;
    if (beside >= 38 && sharpAt({ w, h: height })) {
      const h = (height - GAP * (others.length - 1)) / others.length;
      return {
        ...strip(area, below, [], ratio, isVideo),
        pictures: [
          { index: main, box: { x: area.x, y: area.y, w, h: height } },
          ...others.map((index, i) => ({
            index,
            box: { x: area.x + w + GAP, y: area.y + i * (h + GAP), w: beside, h },
          })),
        ],
      };
    }
  }
  const wide = { w: area.w, h: Math.min(height, area.w / ratio) };
  if (ratio > (isVideo ? 1.4 : 2) && sharpAt(wide)) {
    const small = strip(area, area.y + wide.h + GAP, others.slice(0, stripStills), ratio, isVideo);
    return {
      ...small,
      pictures: [{ index: main, box: { x: area.x, y: area.y, ...wide } }, ...small.pictures],
    };
  }

  // Everything else, photos first of all: the whole picture, uncut, with the text at its side.
  const w = Math.min(area.w - TEXT_GAP - 48, HALF_HEIGHT * ratio, widthAtMinDpi(size.w));
  const h = w / ratio;
  const textW = area.w - w - TEXT_GAP;
  const text = {
    x: flip ? area.x : area.x + w + TEXT_GAP,
    y: area.y,
    w: textW,
    h: Math.max(h, 60) - (isVideo ? QR_SIZE + GAP : 0),
  };
  return {
    pictures: [{ index: main, box: { x: flip ? area.x + textW + TEXT_GAP : area.x, y: area.y, w, h } }],
    text,
    ...(isVideo && { qr: { x: text.x, y: text.y + text.h + GAP, w: QR_SIZE, h: QR_SIZE } }),
  };
}

/** A page for one moment, as large as it goes, with the text below. The page a month begins with
 * also has room for its name. */
export function placeFull(
  { size, count, main, isVideo }: Pictures,
  withHeading: boolean,
): Placement & { heading?: Box } {
  const ratio = size.w / size.h;
  const others = Array.from({ length: count }, (_, i) => i).filter((i) => i !== main);
  const headingH = withHeading ? MONTH_HEADING : 0;
  const room = CONTENT.h - headingH - STRIP - GAP;
  const sharpW = widthAtMinDpi(size.w);
  const boxes: Placement['pictures'] = [];
  let used: number;

  if (ratio < 1 && others.length > 0 && sharpW >= 100) {
    // Upright: the large still, and the others stacked at its side.
    const w = Math.min(room * ratio, sharpW, CONTENT.w - GAP - 50);
    used = w / ratio;
    const h = (used - GAP * (others.length - 1)) / others.length;
    const sideW = Math.min(CONTENT.w - w - GAP, h * ratio * 1.2);
    const x = CONTENT.x + (CONTENT.w - w - GAP - sideW) / 2;
    boxes.push({ index: main, box: { x, y: 0, w, h: used } });
    others.forEach((index, i) =>
      boxes.push({ index, box: { x: x + w + GAP, y: i * (h + GAP), w: sideW, h } }),
    );
  } else {
    const w = Math.min(CONTENT.w, room * ratio, sharpW);
    used = w / ratio;
    boxes.push({ index: main, box: { x: CONTENT.x + (CONTENT.w - w) / 2, y: 0, w, h: used } });
    const smallW = (w - GAP * (others.length - 1)) / Math.max(1, others.length);
    const smallH = smallW / ratio;
    if (others.length > 1 && used + GAP + smallH <= room) {
      others.forEach((index, i) =>
        boxes.push({
          index,
          box: { x: boxes[0].box.x + i * (smallW + GAP), y: used + GAP, w: smallW, h: smallH },
        }),
      );
      used += GAP + smallH;
    }
  }

  // What stays free goes above and below, a little more below. Everything keeps to the edges of
  // the pictures, unless they are so narrow that the text would suffer.
  const top = CONTENT.y + (room - used) * 0.4;
  const y = top + headingH;
  const left = Math.min(...boxes.map(({ box }) => box.x), CONTENT.x + 35);
  const column = { x: left, y, w: PAGE.w - 2 * left, h: used };
  return {
    ...strip(column, y + used + GAP, [], ratio, isVideo),
    pictures: boxes.map(({ index, box }) => ({ index, box: { ...box, y: box.y + y } })),
    ...(withHeading && { heading: { ...column, y: top, h: headingH } }),
  };
}

/** For a moment whose picture cannot be had: its words, and the code of a video. */
export const placeWithoutPicture = (area: Box, isVideo: boolean): Placement =>
  strip(area, area.y, [], 1, isVideo);

/** The row under the pictures: small stills, the text, and the code at the right. */
function strip(
  area: Box,
  y: number,
  stills: number[],
  ratio: number,
  isVideo: boolean,
): Placement {
  const smallW = STRIP * Math.min(ratio, 1.8);
  const pictures = stills.map((index, i) => ({
    index,
    box: { x: area.x + i * (smallW + GAP), y, w: smallW, h: STRIP },
  }));
  const left = area.x + (stills.length > 0 ? stills.length * (smallW + GAP) + GAP : 0);
  const right = area.x + area.w;
  return {
    pictures,
    text: { x: left, y: y + 1, w: right - left - (isVideo ? QR_SIZE + TEXT_GAP : 0), h: STRIP - 1 },
    ...(isVideo && { qr: { x: right - QR_SIZE, y: y + 2, w: QR_SIZE, h: QR_SIZE } }),
  };
}

/** The part of a picture that fills a box of another shape, from its middle. */
export function cropToFill(picture: Size, box: Size): Box {
  const scale = Math.min(picture.w / box.w, picture.h / box.h);
  const w = box.w * scale;
  const h = box.h * scale;
  return { x: (picture.w - w) / 2, y: (picture.h - h) / 2, w, h };
}

/** Where a moment goes: a page of its own, or the upper or lower half of one. */
export type Slot = { kind: 'full'; opensMonth: boolean } | { kind: 'half'; position: 0 | 1 };

const OPENER_MIN_MOMENTS = 3;
/** Cover, how to read the book, and the back. */
const OUTER_PAGES = 3;
/** Bound books need a multiple of four. */
const missingPages = (pages: number) => -pages & 3;

/** The places for a book, given the month of each moment. A month with enough moments begins on a
 * page of its own, and no page stays half empty. */
export function planSlots(months: string[]): Slot[] {
  const { slots, shared } = fillPages(months, new Set());
  // Some shared pages become two, to reach a multiple of four with pictures and not empty pages.
  const wanted = Math.min(missingPages(countPages(slots)), shared);
  if (wanted === 0) return slots;
  const spread = Array.from({ length: wanted }, (_, i) =>
    Math.floor(((i + 0.5) * shared) / wanted),
  );
  return fillPages(months, new Set(spread)).slots;
}

/** `spread` numbers the shared pages whose two moments get a page each instead. */
function fillPages(months: string[], spread: Set<number>): { slots: Slot[]; shared: number } {
  const perMonth = new Map<string, number>();
  for (const month of months) perMonth.set(month, (perMonth.get(month) ?? 0) + 1);
  const opensMonth = (i: number) =>
    i < months.length &&
    months[i] !== months[i - 1] &&
    perMonth.get(months[i])! >= OPENER_MIN_MOMENTS;

  const slots: Slot[] = [];
  let shared = 0;
  while (slots.length < months.length) {
    const i = slots.length;
    if (opensMonth(i)) {
      slots.push({ kind: 'full', opensMonth: true });
    } else if (i === months.length - 1 || opensMonth(i + 1)) {
      slots.push({ kind: 'full', opensMonth: false });
    } else if (spread.has(shared++)) {
      slots.push({ kind: 'full', opensMonth: false }, { kind: 'full', opensMonth: false });
    } else {
      slots.push({ kind: 'half', position: 0 }, { kind: 'half', position: 1 });
    }
  }
  return { slots, shared };
}

const countPages = (slots: Slot[]) =>
  OUTER_PAGES + slots.filter((s) => s.kind === 'full' || s.position === 0).length;

/** Empty pages at the end, for writing by hand, when a short book needs them. */
export const notePages = (slots: Slot[]) => missingPages(countPages(slots));

export const pagesOfBook = (slots: Slot[]) => countPages(slots) + notePages(slots);
