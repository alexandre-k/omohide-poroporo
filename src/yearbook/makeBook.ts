import qrcode from 'qrcode-generator';
import type { MomentItem } from '../types';
import { captionOf, monthName } from './choose';
import type { BookFont } from './font';
import {
  CONTENT,
  HALF_HEIGHT,
  PAGE,
  notePages,
  placeHalf,
  placeWithoutPicture,
  placeFull,
  planSlots,
  type Pictures,
  type Placement,
  type Size,
} from './layout';
import { PdfWriter, type Box, type Color, type JpegPicture, type PdfPage } from './pdf';
import { breakText, fitText, toLetters, widthOf, type Letter, type TextLines } from './text';

export interface BookPlan {
  title: string;
  familyName: string;
  /** In the order of the book. */
  moments: MomentItem[];
  coverId: string;
  /** The second to show large, for videos where someone chose it. */
  picks: ReadonlyMap<string, number>;
  /** Short names of the people in a moment. */
  namesOf: (moment: MomentItem) => string[];
  madeOn: Date;
}

/** What needs a browser. */
export interface BookTools<P extends Pictures & { fromPreview: boolean }> {
  font: BookFont;
  load(moment: MomentItem, pick: number | undefined, signal: AbortSignal): Promise<P>;
  /** Cuts picture `index` to the shape of a box given in millimetres. */
  encode(pictures: P, index: number, box: Size): Promise<JpegPicture>;
  release(pictures: P): void;
  drawLetter(text: string, color: string): Promise<JpegPicture>;
}

export interface MadeBook {
  pdf: Blob;
  pages: number;
  /** Shown from the small preview, because the original could not be read. */
  soft: MomentItem[];
  /** Only words in the book: neither the original nor the preview could be read. */
  missing: MomentItem[];
}

const INK: Color = [0.14, 0.1, 0.09];
const QUIET: Color = [0.42, 0.33, 0.31];
const ACCENT: Color = [0.6, 0.2, 0.14];
const RULE: Color = [0.87, 0.75, 0.73];

type Draw = (page: PdfPage) => void;

export async function makeBook<P extends Pictures & { fromPreview: boolean }>(
  plan: BookPlan,
  tools: BookTools<P>,
  { signal, onProgress }: { signal: AbortSignal; onProgress: (done: number) => void },
): Promise<MadeBook> {
  const { font } = tools;
  const writer = new PdfWriter(font, PAGE);
  const type = new Typesetter(font, writer, tools.drawLetter);
  const slots = planSlots(plan.moments.map(monthName));
  const soft: MomentItem[] = [];
  const missing: MomentItem[] = [];
  let cover: { picture: JpegPicture; box: Size } | undefined;
  let open: { draws: Draw[]; months: string[] } | undefined;

  const closePage = async (withHeader = true) => {
    if (!open) return;
    const { draws, months } = open;
    open = undefined;
    // The cover and the page after it come first, though they are drawn last.
    const number = writer.pageCount + 3;
    const folio = await type.line(String(number));
    const header = withHeader ? await type.line([...new Set(months)].join('・')) : [];
    writer.addPage((page) => {
      draws.forEach((draw) => draw(page));
      type.draw(page, header, CONTENT.x, 16.5, 4.2, ACCENT);
      type.draw(page, folio, (PAGE.w - widthOf(folio) * 2.8) / 2, 288, 2.8, QUIET);
    });
  };

  for (const [i, moment] of plan.moments.entries()) {
    signal.throwIfAborted();
    onProgress(i);
    const month = monthName(moment);
    const slot = slots[i];
    const area =
      slot.kind === 'full'
        ? CONTENT
        : {
            ...CONTENT,
            y: slot.position === 0 ? CONTENT.y : CONTENT.y + CONTENT.h - HALF_HEIGHT,
            h: HALF_HEIGHT,
          };
    const draws: Draw[] = [];
    let heading: Box | undefined;

    const place = async (pictures: P): Promise<Placement> => {
      let placement: Placement;
      if (slot.kind === 'full') {
        ({ heading, ...placement } = placeFull(pictures, slot.opensMonth));
      } else {
        // A long caption gets the room of the small stills beside it.
        let stripStills = 2;
        do {
          placement = placeHalf(area, pictures, { flip: slot.position === 1, stripStills });
        } while (!type.fits(moment, placement.text) && stripStills-- > 0);
      }
      for (const { index, box } of placement.pictures) {
        const id = writer.addPicture(await tools.encode(pictures, index, box));
        draws.push((page) => page.picture(id, box));
      }
      if (moment.id === plan.coverId || !cover) {
        const box = coverBox(pictures.size);
        cover = { box, picture: await tools.encode(pictures, pictures.main, box) };
      }
      return placement;
    };

    let placement: Placement;
    try {
      const pictures = await tools.load(moment, plan.picks.get(moment.id), signal);
      try {
        placement = await place(pictures);
        if (pictures.fromPreview) soft.push(moment);
      } finally {
        tools.release(pictures);
      }
    } catch (error) {
      signal.throwIfAborted();
      missing.push(moment);
      draws.length = 0;
      heading = undefined;
      // Nothing at all after several tries: the album cannot be reached.
      if (missing.length >= 5 && missing.length === i + 1) throw error;
      placement = placeWithoutPicture(area, moment.type === 'video');
    }

    if (placement.qr) {
      const modules = qrBoxes(moment.shareLink, placement.qr);
      draws.push((page) => page.fill(modules, INK));
    }
    if (heading) {
      const { x, y } = heading;
      const name = await type.line(month);
      draws.push((page) => type.draw(page, name, x, y + 13, 13, ACCENT));
    }
    draws.push(await type.words(moment, plan.namesOf(moment), placement.text));

    open ??= { draws: [], months: [] };
    open.draws.push(...draws);
    open.months.push(month);
    if (slot.kind === 'full' || slot.position === 1) await closePage(!heading);
  }
  signal.throwIfAborted();
  onProgress(plan.moments.length);
  if (!cover) throw new Error('no pictures');

  const notes = await type.line('ひとこと');
  for (let i = 0; i < notePages(slots); i++) {
    writer.addPage((page) => {
      type.draw(page, notes, CONTENT.x, 16.5, 4.2, ACCENT);
      page.fill(ruledLines(CONTENT), RULE);
    });
  }

  writer.addPage(await backPage(plan, type));
  writer.addPage(await aboutPage(plan, type), 0);
  writer.addPage(await coverPage(plan, writer.addPicture(cover.picture), cover.box, type), 0);
  return { pdf: writer.finish(plan.title), pages: writer.pageCount, soft, missing };
}

/** Sets text, and turns letters the font does not have into pictures. */
class Typesetter {
  private readonly drawn = new Map<string, number>();

  constructor(
    private readonly font: BookFont,
    private readonly writer: PdfWriter,
    private readonly drawLetter: (text: string, color: string) => Promise<JpegPicture>,
  ) {}

  async line(text: string): Promise<Letter[]> {
    const letters = toLetters(text, this.font);
    await this.prepare([letters]);
    return letters;
  }

  /** As large as it can be on up to `maxLines` lines. */
  async lines(text: string, w: number, size: number, maxLines: number): Promise<TextLines> {
    const set = fitText(text, this.font, { w, h: maxLines * size * 1.55 }, size, size * 0.5);
    await this.prepare(set.lines);
    return set;
  }

  async paragraph(text: string, w: number, size: number): Promise<TextLines> {
    const lines = breakText(text, this.font, w / size);
    await this.prepare(lines);
    return { size, lineHeight: size * 1.7, lines };
  }

  /** `y` is the line the letters stand on. */
  draw(page: PdfPage, letters: Letter[], x: number, y: number, size: number, color: Color) {
    let run: number[] = [];
    let runX = x;
    const flush = () => {
      page.text(run, runX, y, size, color);
      run = [];
    };
    for (const letter of letters) {
      if (letter.codePoints.length > 0) {
        if (run.length === 0) runX = x;
        run.push(...letter.codePoints);
      } else {
        flush();
        const picture = this.drawn.get(letter.text);
        if (picture) page.picture(picture, { x, y: y - size * 0.86, w: size, h: size });
      }
      x += letter.width * size;
    }
    flush();
  }

  drawLines(page: PdfPage, text: TextLines, box: { x: number; y: number }, color: Color) {
    text.lines.forEach((line, i) =>
      this.draw(page, line, box.x, box.y + text.size * 0.9 + i * text.lineHeight, text.size, color),
    );
  }

  drawCentred(page: PdfPage, text: TextLines, y: number, color: Color) {
    text.lines.forEach((line, i) => {
      const x = (PAGE.w - widthOf(line) * text.size) / 2;
      this.draw(page, line, x, y + text.size * 0.9 + i * text.lineHeight, text.size, color);
    });
  }

  private captionArea(box: Box) {
    return { x: box.x, y: box.y + 5.6, w: box.w, h: box.h - 5.6 };
  }

  fits(moment: MomentItem, box: Box): boolean {
    return fitText(captionOf(moment), this.font, this.captionArea(box), 3.6, 3).complete;
  }

  /** The date, who is in it, and the caption. */
  async words(moment: MomentItem, names: string[], box: Box): Promise<Draw> {
    const size = 2.9;
    const taken = new Date(moment.capturedAt);
    const date = await this.line(`${taken.getMonth() + 1}月${taken.getDate()}日`);
    const dateW = widthOf(date) * size + 3;
    const who = fitText(names.join('・'), this.font, { w: box.w - dateW, h: size }, size, 2.3);
    const caption = fitText(captionOf(moment), this.font, this.captionArea(box), 3.6, 2.6);
    await this.prepare([...who.lines, ...caption.lines]);
    return (page) => {
      this.draw(page, date, box.x, box.y + size, size, ACCENT);
      if (who.lines[0]) this.draw(page, who.lines[0], box.x + dateW, box.y + size, who.size, QUIET);
      this.drawLines(page, caption, this.captionArea(box), INK);
    };
  }

  private async prepare(lines: Letter[][]) {
    for (const { text, codePoints } of lines.flat()) {
      if (codePoints.length > 0 || this.drawn.has(text)) continue;
      this.drawn.set(text, this.writer.addPicture(await this.drawLetter(text, '#241917')));
    }
  }
}

/** Cut a little when the picture is very long or very wide. */
function coverBox({ w, h }: Size): Size {
  const ratio = Math.min(1.5, Math.max(0.75, w / h));
  const width = Math.min(CONTENT.w, 200 * ratio);
  return { w: width, h: width / ratio };
}

async function coverPage(
  plan: BookPlan,
  id: number,
  box: Size,
  type: Typesetter,
): Promise<Draw> {
  const title = await type.lines(plan.title, CONTENT.w, 11, 2);
  const family = await type.lines(plan.familyName, CONTENT.w, 4.6, 1);
  const titleH = title.lines.length * title.lineHeight;
  const top = (PAGE.h - box.h - 12 - titleH - 10) / 2;
  return (page) => {
    page.picture(id, { ...box, x: (PAGE.w - box.w) / 2, y: top });
    type.drawCentred(page, title, top + box.h + 12, INK);
    type.drawCentred(page, family, top + box.h + 12 + titleH + 3, ACCENT);
  };
}

async function aboutPage(plan: BookPlan, type: Typesetter): Promise<Draw> {
  const { moments } = plan;
  const videos = moments.filter((m) => m.type === 'video').length;
  const photos = moments.length - videos;
  const counts = [videos && `動画${videos}本`, photos && `写真${photos}枚`].filter(Boolean).join('と');
  const names = [...new Set(moments.flatMap(plan.namesOf))].join('・');
  const w = 120;
  const texts = [
    await type.paragraph([counts, names].filter(Boolean).join('\n'), w, 3.6),
    ...(videos > 0
      ? [
          await type.paragraph(
            '動画のそばにある四角いコードをスマートフォンのカメラで読み取ると、その動画を見られます。',
            w,
            3.6,
          ),
          await type.paragraph(
            '見られるのは、アルバムに参加している家族だけです。ログインの画面が出たら、ログインしてからもう一度読み取ってください。',
            w,
            3.6,
          ),
        ]
      : []),
  ];
  const height = texts.reduce((sum, t) => sum + t.lines.length * t.lineHeight + 7, 0);
  return (page) => {
    let y = CONTENT.y + CONTENT.h - height;
    for (const text of texts) {
      type.drawLines(page, text, { x: CONTENT.x, y }, QUIET);
      y += text.lines.length * text.lineHeight + 7;
    }
  };
}

async function backPage(plan: BookPlan, type: Typesetter): Promise<Draw> {
  const title = await type.lines(plan.title, 120, 4.6, 1);
  const on = plan.madeOn;
  const made = await type.lines(
    `${on.getFullYear()}年${on.getMonth() + 1}月${on.getDate()}日 ${plan.familyName}`,
    120,
    3.2,
    1,
  );
  return (page) => {
    type.drawCentred(page, title, 252, INK);
    type.drawCentred(page, made, 261, QUIET);
  };
}

function ruledLines(box: Box): Box[] {
  const gap = 11;
  return Array.from({ length: Math.floor(box.h / gap) }, (_, i) => ({
    x: box.x,
    y: box.y + (i + 1) * gap,
    w: box.w,
    h: 0.15,
  }));
}

/** The dark squares of a QR code, joined along each row. It can still be read with a small stain. */
export function qrBoxes(link: string, box: Box): Box[] {
  const code = qrcode(0, 'M');
  code.addData(link);
  code.make();
  const count = code.getModuleCount();
  const size = box.w / count;
  const boxes: Box[] = [];
  for (let row = 0; row < count; row++) {
    for (let col = 0; col < count; col++) {
      if (!code.isDark(row, col)) continue;
      const from = col;
      while (col + 1 < count && code.isDark(row, col + 1)) col++;
      // Slightly taller than a row, so that no hairline shows between two of them.
      boxes.push({
        x: box.x + from * size,
        y: box.y + row * size,
        w: (col + 1 - from) * size,
        h: size * 1.02,
      });
    }
  }
  return boxes;
}
