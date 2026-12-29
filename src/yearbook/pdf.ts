import type { BookFont } from './font';

/** Millimetres from the top left corner of the page. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface JpegPicture {
  blob: Blob;
  width: number;
  height: number;
}

const POINTS_PER_MM = 72 / 25.4;
const latin1 = (text: string) => Uint8Array.from(text, (c) => c.charCodeAt(0));
const num = (value: number) => String(Math.round(value * 1000) / 1000);
const hex4 = (value: number) => value.toString(16).padStart(4, '0');

/** Writes a PDF piece by piece. Pictures stay the JPEG blobs they came as, which the browser can
 * keep outside its memory; a long book would not fit in a phone's otherwise. */
export class PdfWriter {
  private parts: BlobPart[] = [];
  private size = 0;
  private offsets: number[] = [];
  private pages: number[] = [];
  private readonly catalogId = this.reserve();
  private readonly pagesId = this.reserve();
  private readonly fontId = this.reserve();

  constructor(
    private readonly font: BookFont,
    private readonly pageMm: { w: number; h: number },
  ) {
    // The second line tells programs that the file is not plain text.
    this.write('%PDF-1.4\n%\u00e2\u00e3\u00cf\u00d3\n');
  }

  get pageCount() {
    return this.pages.length;
  }

  addPicture(picture: JpegPicture): number {
    const id = this.reserve();
    this.object(
      id,
      `<< /Type /XObject /Subtype /Image /Width ${picture.width} /Height ${picture.height} ` +
        `/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${picture.blob.size} >>`,
      picture.blob,
    );
    return id;
  }

  /** `at` is the page's place in the book; the end when left out. */
  addPage(draw: (page: PdfPage) => void, at = this.pages.length) {
    const page = new PdfPage(this.font, this.pageMm.h);
    draw(page);
    const content = latin1(page.content.join('\n'));
    const contentId = this.reserve();
    this.object(contentId, `<< /Length ${content.length} >>`, content);

    const id = this.reserve();
    const box = `[0 0 ${num(this.pageMm.w * POINTS_PER_MM)} ${num(this.pageMm.h * POINTS_PER_MM)}]`;
    const pictures = [...page.pictures].map((p) => `/P${p} ${p} 0 R`).join(' ');
    this.object(
      id,
      `<< /Type /Page /Parent ${this.pagesId} 0 R /MediaBox ${box} /TrimBox ${box} ` +
        `/Resources << /Font << /F ${this.fontId} 0 R >> /XObject << ${pictures} >> >> ` +
        `/Contents ${contentId} 0 R >>`,
    );
    this.pages.splice(at, 0, id);
  }

  finish(title: string): Blob {
    this.writeFont();
    this.object(
      this.pagesId,
      `<< /Type /Pages /Count ${this.pages.length} /Kids [${this.pages.map((p) => `${p} 0 R`).join(' ')}] >>`,
    );
    this.object(
      this.catalogId,
      `<< /Type /Catalog /Pages ${this.pagesId} 0 R /Lang (ja) /ViewerPreferences << /DisplayDocTitle true >> >>`,
    );
    const infoId = this.reserve();
    this.object(infoId, `<< /Title <feff${utf16(title)}> >>`);

    const xref = this.size;
    this.write(
      `xref\n0 ${this.offsets.length + 1}\n0000000000 65535 f \n` +
        this.offsets.map((at) => `${String(at).padStart(10, '0')} 00000 n \n`).join('') +
        `trailer\n<< /Size ${this.offsets.length + 1} /Root ${this.catalogId} 0 R /Info ${infoId} 0 R >>\n` +
        `startxref\n${xref}\n%%EOF\n`,
    );
    return new Blob(this.parts, { type: 'application/pdf' });
  }

  private writeFont() {
    const { file, glyphs, ascent, descent, bbox } = this.font.subset();
    const fileId = this.reserve();
    this.object(fileId, `<< /Length ${file.length} /Length1 ${file.length} >>`, file);

    // The six letters say that the font is a part of the whole one.
    const name = 'OMOIDE+BookFont';
    const descriptorId = this.reserve();
    this.object(
      descriptorId,
      `<< /Type /FontDescriptor /FontName /${name} /Flags 4 /FontBBox [${bbox.join(' ')}] ` +
        `/ItalicAngle 0 /Ascent ${ascent} /Descent ${descent} /CapHeight ${ascent} /StemV 80 /FontFile2 ${fileId} 0 R >>`,
    );
    const cidFontId = this.reserve();
    this.object(
      cidFontId,
      `<< /Type /Font /Subtype /CIDFontType2 /BaseFont /${name} /CIDToGIDMap /Identity ` +
        `/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> ` +
        `/FontDescriptor ${descriptorId} 0 R /W [0 [${glyphs.map((g) => g.width).join(' ')}]] >>`,
    );
    const toUnicode = latin1(toUnicodeMap(glyphs));
    const toUnicodeId = this.reserve();
    this.object(toUnicodeId, `<< /Length ${toUnicode.length} >>`, toUnicode);
    this.object(
      this.fontId,
      `<< /Type /Font /Subtype /Type0 /BaseFont /${name} /Encoding /Identity-H ` +
        `/DescendantFonts [${cidFontId} 0 R] /ToUnicode ${toUnicodeId} 0 R >>`,
    );
  }

  private reserve(): number {
    return this.offsets.push(0);
  }

  private object(id: number, dictionary: string, stream?: Uint8Array | Blob) {
    this.offsets[id - 1] = this.size;
    this.write(`${id} 0 obj\n${dictionary}\n`);
    if (stream) {
      this.write('stream\n');
      this.parts.push(stream as BlobPart);
      this.size += stream instanceof Blob ? stream.size : stream.length;
      this.write('\nendstream\n');
    }
    this.write('endobj\n');
  }

  private write(text: string) {
    const bytes = latin1(text);
    this.parts.push(bytes);
    this.size += bytes.length;
  }
}

/** Collects what one page shows. */
export class PdfPage {
  readonly content: string[] = [];
  readonly pictures = new Set<number>();

  constructor(
    private readonly font: BookFont,
    private readonly heightMm: number,
  ) {}

  picture(id: number, box: Box) {
    this.pictures.add(id);
    const { x, y, w, h } = this.toPoints(box);
    this.content.push(`q ${num(w)} 0 0 ${num(h)} ${num(x)} ${num(y)} cm /P${id} Do Q`);
  }

  fill(boxes: Box[], color: Color) {
    const rects = boxes.map((box) => {
      const { x, y, w, h } = this.toPoints(box);
      return `${num(x)} ${num(y)} ${num(w)} ${num(h)} re`;
    });
    this.content.push(`${color.map(num).join(' ')} rg`, ...rects, 'f');
  }

  /** `y` is the line the letters stand on, `size` the font size in millimetres. */
  text(characters: number[], x: number, y: number, size: number, color: Color) {
    if (characters.length === 0) return;
    const glyphs = characters.map((c) => hex4(this.font.use(c))).join('');
    const at = this.toPoints({ x, y, w: 0, h: 0 });
    this.content.push(
      `BT ${color.map(num).join(' ')} rg /F ${num(size * POINTS_PER_MM)} Tf ` +
        `${num(at.x)} ${num(at.y)} Td <${glyphs}> Tj ET`,
    );
  }

  private toPoints({ x, y, w, h }: Box): Box {
    return {
      x: x * POINTS_PER_MM,
      y: (this.heightMm - y - h) * POINTS_PER_MM,
      w: w * POINTS_PER_MM,
      h: h * POINTS_PER_MM,
    };
  }
}

/** Red, green and blue from 0 to 1. */
export type Color = [number, number, number];

/** Lets people search the text of the book and copy it. */
function toUnicodeMap(glyphs: Array<{ codePoint: number | null }>): string {
  const lines = glyphs.flatMap(({ codePoint }, i) =>
    codePoint === null ? [] : [`<${hex4(i)}> <${utf16(String.fromCodePoint(codePoint))}>`],
  );
  const blocks: string[] = [];
  for (let i = 0; i < lines.length; i += 100) {
    const block = lines.slice(i, i + 100);
    blocks.push(`${block.length} beginbfchar\n${block.join('\n')}\nendbfchar`);
  }
  return [
    '/CIDInit /ProcSet findresource begin',
    '12 dict begin',
    'begincmap',
    '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def',
    '/CMapName /Adobe-Identity-UCS def',
    '/CMapType 2 def',
    '1 begincodespacerange\n<0000> <ffff>\nendcodespacerange',
    ...blocks,
    'endcmap',
    'CMapName currentdict /CMap defineresource pop',
    'end',
    'end',
  ].join('\n');
}

function utf16(text: string): string {
  return Array.from({ length: text.length }, (_, i) => hex4(text.charCodeAt(i))).join('');
}
