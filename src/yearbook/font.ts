/** The part of a TrueType font a PDF needs: which glyph a character has, how wide it is, and a
 * small font file holding only the glyphs that were used. */
export interface BookFont {
  /** False: the font cannot draw this character. */
  has(codePoint: number): boolean;
  /** Advance width, for a font size of 1. */
  width(codePoint: number): number;
  /** Number of the character's glyph in `subset()`. */
  use(codePoint: number): number;
  subset(): FontSubset;
}

export interface FontSubset {
  file: Uint8Array;
  /** Per glyph: the advance width for a font size of 1000, and the character it stands for. */
  glyphs: Array<{ width: number; codePoint: number | null }>;
  ascent: number;
  descent: number;
  bbox: [number, number, number, number];
}

const COMPOSITE_ARGS_ARE_WORDS = 0x0001;
const COMPOSITE_HAS_SCALE = 0x0008;
const COMPOSITE_MORE = 0x0020;
const COMPOSITE_HAS_XY_SCALE = 0x0040;
const COMPOSITE_HAS_2X2 = 0x0080;

export function parseFont(bytes: Uint8Array): BookFont {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const tables = new Map<string, { offset: number; length: number }>();
  for (let i = 0; i < view.getUint16(4); i++) {
    const at = 12 + 16 * i;
    const tag = String.fromCharCode(...bytes.subarray(at, at + 4));
    tables.set(tag, { offset: view.getUint32(at + 8), length: view.getUint32(at + 12) });
  }
  const table = (tag: string) => {
    const found = tables.get(tag);
    if (!found) throw new Error(`font has no ${tag} table`);
    return found;
  };

  const head = table('head').offset;
  const unitsPerEm = view.getUint16(head + 18);
  const longLoca = view.getInt16(head + 50) === 1;
  const hhea = table('hhea').offset;
  const metricCount = view.getUint16(hhea + 34);
  const hmtx = table('hmtx').offset;
  const loca = table('loca').offset;
  const glyf = table('glyf').offset;
  const glyphOf = readCmap(view, table('cmap').offset);

  const metric = (glyph: number) => {
    const last = Math.min(glyph, metricCount - 1);
    return {
      advance: view.getUint16(hmtx + 4 * last),
      bearing:
        glyph < metricCount
          ? view.getInt16(hmtx + 4 * glyph + 2)
          : view.getInt16(hmtx + 4 * metricCount + 2 * (glyph - metricCount)),
    };
  };
  const outline = (glyph: number) => {
    const at = (n: number) =>
      longLoca ? view.getUint32(loca + 4 * n) : 2 * view.getUint16(loca + 2 * n);
    return bytes.slice(glyf + at(glyph), glyf + at(glyph + 1));
  };

  // Position = number in the subset. Glyph 0 (the empty box) always comes first.
  const used: Array<{ glyph: number; codePoint: number | null }> = [{ glyph: 0, codePoint: null }];
  const newNumber = new Map<number, number>([[0, 0]]);
  const add = (glyph: number, codePoint: number | null) => {
    let number = newNumber.get(glyph);
    if (number === undefined) {
      number = used.length;
      newNumber.set(glyph, number);
      used.push({ glyph, codePoint });
    }
    return number;
  };

  const thousandths = (units: number) => Math.round((units * 1000) / unitsPerEm);

  return {
    has: (codePoint) => glyphOf(codePoint) !== 0,
    width: (codePoint) => metric(glyphOf(codePoint)).advance / unitsPerEm,
    use: (codePoint) => add(glyphOf(codePoint), codePoint),
    subset() {
      const outlines: Uint8Array[] = [];
      // Grows while it runs: an accented letter brings in the letter and the accent.
      for (let i = 0; i < used.length; i++) {
        const data = outline(used[i].glyph);
        renumberParts(data, (glyph) => add(glyph, null));
        outlines.push(data);
      }
      const metrics = used.map(({ glyph }) => metric(glyph));
      const copy = (tag: string) => {
        const { offset, length } = table(tag);
        return bytes.slice(offset, offset + length);
      };

      const newLoca = new DataView(new ArrayBuffer(4 * (used.length + 1)));
      let size = 0;
      outlines.forEach((data, i) => {
        size += data.length + (-data.length & 3);
        newLoca.setUint32(4 * (i + 1), size);
      });
      const newGlyf = new Uint8Array(size);
      outlines.forEach((data, i) => newGlyf.set(data, newLoca.getUint32(4 * i)));

      const newHmtx = new DataView(new ArrayBuffer(4 * used.length));
      metrics.forEach(({ advance, bearing }, i) => {
        newHmtx.setUint16(4 * i, advance);
        newHmtx.setInt16(4 * i + 2, bearing);
      });
      const newHead = copy('head');
      new DataView(newHead.buffer).setInt16(50, 1);
      const newHhea = copy('hhea');
      new DataView(newHhea.buffer).setUint16(34, used.length);
      const newMaxp = copy('maxp');
      new DataView(newMaxp.buffer).setUint16(4, used.length);

      const parts: Array<[string, Uint8Array]> = [
        ['glyf', newGlyf],
        ['head', newHead],
        ['hhea', newHhea],
        ['hmtx', new Uint8Array(newHmtx.buffer)],
        ['loca', new Uint8Array(newLoca.buffer)],
        ['maxp', newMaxp],
      ];
      // Programs that run in some fonts, which their glyphs may call.
      for (const tag of ['cvt ', 'fpgm', 'prep']) {
        if (tables.has(tag)) parts.push([tag, copy(tag)]);
      }
      return {
        file: writeFontFile(parts),
        glyphs: used.map(({ codePoint }, i) => ({
          codePoint,
          width: thousandths(metrics[i].advance),
        })),
        ascent: thousandths(view.getInt16(hhea + 4)),
        descent: thousandths(view.getInt16(hhea + 6)),
        bbox: [36, 38, 40, 42].map((at) => thousandths(view.getInt16(head + at))) as [
          number,
          number,
          number,
          number,
        ],
      };
    },
  };
}

/** Looks characters up in the font's Unicode table, in the two forms fonts use today. */
function readCmap(view: DataView, cmap: number): (codePoint: number) => number {
  let best: { at: number; format: number } | undefined;
  for (let i = 0; i < view.getUint16(cmap + 2); i++) {
    const at = cmap + view.getUint32(cmap + 4 + 8 * i + 4);
    const format = view.getUint16(at);
    if ((format === 4 || format === 12) && format > (best?.format ?? 0)) best = { at, format };
  }
  if (!best) throw new Error('font has no usable cmap table');
  const { at, format } = best;

  if (format === 12) {
    const groups = view.getUint32(at + 12);
    return (codePoint) => {
      for (let i = 0; i < groups; i++) {
        const group = at + 16 + 12 * i;
        if (codePoint > view.getUint32(group + 4)) continue;
        const first = view.getUint32(group);
        return codePoint < first ? 0 : view.getUint32(group + 8) + codePoint - first;
      }
      return 0;
    };
  }

  const doubled = view.getUint16(at + 6);
  const ends = at + 14;
  const starts = ends + doubled + 2;
  const deltas = starts + doubled;
  const offsets = deltas + doubled;
  return (codePoint) => {
    if (codePoint > 0xffff) return 0;
    for (let i = 0; i < doubled; i += 2) {
      if (codePoint > view.getUint16(ends + i)) continue;
      const start = view.getUint16(starts + i);
      if (codePoint < start) return 0;
      const delta = view.getUint16(deltas + i);
      const offset = view.getUint16(offsets + i);
      if (offset === 0) return (codePoint + delta) & 0xffff;
      const glyph = view.getUint16(offsets + i + offset + 2 * (codePoint - start));
      return glyph === 0 ? 0 : (glyph + delta) & 0xffff;
    }
    return 0;
  };
}

/** A glyph made of other glyphs names them by number, and those numbers change. */
function renumberParts(outline: Uint8Array, newNumber: (glyph: number) => number) {
  if (outline.length < 10) return;
  const view = new DataView(outline.buffer, outline.byteOffset, outline.byteLength);
  if (view.getInt16(0) >= 0) return;
  let at = 10;
  let flags: number;
  do {
    flags = view.getUint16(at);
    view.setUint16(at + 2, newNumber(view.getUint16(at + 2)));
    at += 4 + (flags & COMPOSITE_ARGS_ARE_WORDS ? 4 : 2);
    if (flags & COMPOSITE_HAS_SCALE) at += 2;
    else if (flags & COMPOSITE_HAS_XY_SCALE) at += 4;
    else if (flags & COMPOSITE_HAS_2X2) at += 8;
  } while (flags & COMPOSITE_MORE);
}

function writeFontFile(parts: Array<[string, Uint8Array]>): Uint8Array {
  parts.sort(([a], [b]) => (a < b ? -1 : 1));
  const padded = (length: number) => length + (-length & 3);
  const headerSize = 12 + 16 * parts.length;
  const file = new Uint8Array(
    parts.reduce((sum, [, data]) => sum + padded(data.length), headerSize),
  );
  const view = new DataView(file.buffer);
  const power = Math.floor(Math.log2(parts.length));
  view.setUint32(0, 0x00010000);
  view.setUint16(4, parts.length);
  view.setUint16(6, 16 * 2 ** power);
  view.setUint16(8, power);
  view.setUint16(10, 16 * (parts.length - 2 ** power));

  let offset = headerSize;
  let headAt = 0;
  parts.forEach(([tag, data], i) => {
    if (tag === 'head') {
      headAt = offset;
      data.fill(0, 8, 12);
    }
    file.set(data, offset);
    const entry = 12 + 16 * i;
    for (let c = 0; c < 4; c++) file[entry + c] = tag.charCodeAt(c);
    view.setUint32(entry + 4, checksum(view, offset, padded(data.length)));
    view.setUint32(entry + 8, offset);
    view.setUint32(entry + 12, data.length);
    offset += padded(data.length);
  });
  view.setUint32(headAt + 8, 0xb1b0afba - checksum(view, 0, file.length));
  return file;
}

function checksum(view: DataView, offset: number, length: number): number {
  let sum = 0;
  for (let i = 0; i < length; i += 4) sum = (sum + view.getUint32(offset + i)) >>> 0;
  return sum;
}
