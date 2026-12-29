import type { BookFont } from './font';

/** One character as a reader sees it. The font may not have it (an emoji, a rare name kanji);
 * then it goes into the book as a small picture. */
export interface Letter {
  text: string;
  /** What the font draws; none for a letter that becomes a picture. */
  codePoints: number[];
  /** For a font size of 1. */
  width: number;
}

export interface TextLines {
  size: number;
  lineHeight: number;
  lines: Letter[][];
}

const LINE_HEIGHT = 1.55;
const NEVER_FIRST = new Set('、。，．,.・:;：；?!？！ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ々ゝゞヽヾ」』）)】〉》〕］]｝}”’…‥〜～');
const NEVER_LAST = new Set('「『（(【〈《〔［[｛{“‘');
const segmenter = new Intl.Segmenter('ja', { granularity: 'grapheme' });
/** Marks that only choose a character's look, like the one that asks for a coloured heart. */
const isLookMark = (c: number) => (c >= 0xfe00 && c <= 0xfe0f) || (c >= 0xe0100 && c <= 0xe01ef);

export function toLetters(text: string, font: BookFont): Letter[] {
  return Array.from(segmenter.segment(text.normalize('NFC')), ({ segment }) => {
    const all = Array.from(segment, (c) => c.codePointAt(0)!);
    const codePoints = all.filter((c) => !isLookMark(c));
    if (all.every((c) => c <= 0x20)) return { text: ' ', codePoints: [0x20], width: font.width(0x20) };
    if (all.includes(0xfe0f) || !codePoints.every((c) => font.has(c))) {
      return { text: segment, codePoints: [], width: 1 };
    }
    return {
      text: segment,
      codePoints,
      width: codePoints.reduce((sum, c) => sum + font.width(c), 0),
    };
  });
}

export const widthOf = (letters: Letter[]) => letters.reduce((sum, l) => sum + l.width, 0);

/** Fills lines of `maxWidth` (in font sizes) the way Japanese books do: anywhere between two
 * characters, but no 。 at the start of a line, no 「 at its end, and no cut Latin word. */
function breakLine(letters: Letter[], maxWidth: number): Letter[][] {
  const inWord = (l: Letter | undefined) => l !== undefined && /^[\p{Script=Latin}\d'’-]+$/u.test(l.text);
  const lines: Letter[][] = [];
  let start = 0;
  while (start < letters.length) {
    let end = start;
    let width = 0;
    while (end < letters.length && (end === start || width + letters[end].width <= maxWidth + 1e-6)) {
      width += letters[end].width;
      end++;
    }
    if (end < letters.length) {
      const mayBreakAt = (at: number) =>
        !NEVER_FIRST.has(letters[at].text) &&
        !NEVER_LAST.has(letters[at - 1].text) &&
        !(inWord(letters[at - 1]) && inWord(letters[at]));
      let better = end;
      while (better > start + 1 && !mayBreakAt(better)) better--;
      if (mayBreakAt(better)) end = better;
    }
    let from = start;
    let to = end;
    while (to > from && letters[to - 1].text === ' ') to--;
    if (lines.length > 0) while (from < to && letters[from].text === ' ') from++;
    if (to > from) lines.push(letters.slice(from, to));
    start = end;
  }
  return lines;
}

export function breakText(text: string, font: BookFont, maxWidth: number): Letter[][] {
  return text
    .split(/\r\n|\r|\n/)
    .flatMap((paragraph) => breakLine(toLetters(paragraph.trim(), font), maxWidth));
}

/** Makes the letters smaller until the text fits, down to `minSize`; what still does not fit ends
 * in …, and `complete` is false. */
export function fitText(
  text: string,
  font: BookFont,
  area: { w: number; h: number },
  size: number,
  minSize: number,
): TextLines & { complete: boolean } {
  for (let s = size; ; s = Math.max(minSize, s - 0.2)) {
    const lineHeight = s * LINE_HEIGHT;
    const lines = breakText(text, font, area.w / s);
    const room = Math.max(1, Math.floor((area.h + s * (LINE_HEIGHT - 1)) / lineHeight + 1e-6));
    if (lines.length <= room) return { size: s, lineHeight, lines, complete: true };
    if (s <= minSize) {
      const shown = lines.slice(0, room);
      const last = [...shown[room - 1]];
      const dots = toLetters('…', font);
      while (last.length > 0 && widthOf(last) + widthOf(dots) > area.w / s) last.pop();
      shown[room - 1] = [...last, ...dots];
      return { size: s, lineHeight, lines: shown, complete: false };
    }
  }
}
