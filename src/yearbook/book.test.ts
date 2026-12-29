import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { MomentItem } from '../types';
import { captionOf, firstChoice, firstYear, momentsOfYear } from './choose';
import { parseFont } from './font';
import {
  CONTENT,
  cropToFill,
  notePages,
  pagesOfBook,
  placeFull,
  placeHalf,
  planSlots,
  type Pictures,
} from './layout';
import { makeBook, qrBoxes, type BookPlan, type BookTools } from './makeBook';
import type { Box } from './pdf';
import { breakText, fitText, toLetters } from './text';

const fontBytes = new Uint8Array(
  readFileSync(new URL('./font/ZenMaruGothic-Medium.ttf', import.meta.url)),
);
const font = parseFont(fontBytes);

const moment = (id: string, day: string, more: Partial<MomentItem> = {}): MomentItem =>
  ({
    id,
    capturedAt: new Date(`${day}T10:00:00`).getTime(),
    daySubtitle: day,
    people: ['hanako'],
    type: 'video',
    caption: '',
    shareLink: `https://album.example.com/?moment=${id}`,
    ...more,
  }) as MomentItem;

const year = (count: number) =>
  Array.from({ length: count }, (_, i) => {
    const day = new Date(2026, Math.floor((i * 12) / count), 1 + (i % 28), 12);
    return moment(`m${i}`, day.toLocaleDateString('sv'));
  });

test('the small font has the same letters, with the same widths', () => {
  const book = parseFont(fontBytes);
  // é is built from two other glyphs, which have to come along.
  const letters = Array.from('はるとé海', (c) => c.codePointAt(0)!);
  const numbers = letters.map((c) => book.use(c));
  const { file, glyphs } = book.subset();
  assert.ok(file.length < 40_000);
  assert.deepEqual(numbers, [1, 2, 3, 4, 5]);
  letters.forEach((c, i) => {
    assert.equal(glyphs[numbers[i]].codePoint, c);
    assert.equal(glyphs[numbers[i]].width, Math.round(1000 * font.width(c)));
  });
  let sum = 0;
  const view = new DataView(file.buffer);
  for (let i = 0; i < file.length; i += 4) sum = (sum + view.getUint32(i)) >>> 0;
  assert.equal(sum, 0xb1b0afba);
});

test('letters the font lacks become pictures', () => {
  const kinds = toLetters('海🎆𠮷❤️', font).map((l) => [l.text, l.codePoints.length > 0]);
  assert.deepEqual(kinds, [['海', true], ['🎆', false], ['𠮷', false], ['❤️', false]]);
});

test('lines break the way Japanese books do', () => {
  const lines = (text: string, width: number) =>
    breakText(text, font, width).map((line) => line.map((l) => l.text).join(''));
  assert.deepEqual(lines('あいうえお。かき', 5), ['あいうえ', 'お。かき']);
  assert.deepEqual(lines('あいうえ「おか」', 5), ['あいうえ', '「おか」']);
  assert.deepEqual(lines('海でIcecreamを', 5), ['海で', 'Icecreamを']);
  assert.deepEqual(lines('一行\n\n二行', 9), ['一行', '二行']);
  assert.deepEqual(lines('。。。。', 2), ['。。', '。。']);
});

test('a long caption gets smaller, and only then loses its end', () => {
  const area = { w: 60, h: 20 };
  assert.equal(fitText('短い', font, area, 3.6, 2.6).size, 3.6);
  const smaller = fitText('あ'.repeat(70), font, area, 3.6, 2.6);
  assert.ok(smaller.complete && smaller.size < 3.6);
  const cut = fitText('あ'.repeat(500), font, area, 3.6, 2.6);
  assert.ok(!cut.complete);
  assert.equal(cut.lines.at(-1)!.at(-1)!.text, '…');
});

test('every picture, text and code stays inside the margins and apart from the others', () => {
  const sizes = [
    { w: 1920, h: 1080 },
    { w: 1080, h: 1920 },
    { w: 1440, h: 1080 },
    { w: 1080, h: 1080 },
    { w: 640, h: 360 },
    { w: 360, h: 640 },
    { w: 2200, h: 1650 },
    { w: 1650, h: 2200 },
    { w: 2200, h: 500 },
  ];
  const overlap = (a: Box, b: Box) =>
    a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01 && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01;
  for (const size of sizes) {
    for (const count of [1, 2, 3]) {
      for (const isVideo of [true, false]) {
        const pictures: Pictures = { size, count: isVideo ? count : 1, main: 0, isVideo };
        const half = { ...CONTENT, h: 125 };
        for (const [area, placed] of [
          [half, placeHalf(half, pictures, { flip: false })],
          [half, placeHalf(half, pictures, { flip: true })],
          [CONTENT, placeFull(pictures, true)],
          [CONTENT, placeFull(pictures, false)],
        ] as const) {
          const boxes = [...placed.pictures.map((p) => p.box), placed.text, placed.qr].filter(
            (box) => box !== undefined,
          );
          const about = JSON.stringify({ size, count, isVideo, placed });
          assert.equal(placed.qr !== undefined, isVideo);
          boxes.forEach((box, i) => {
            assert.ok(box.x >= area.x - 0.01 && box.x + box.w <= area.x + area.w + 0.01, about);
            assert.ok(box.y >= area.y - 0.01 && box.y + box.h <= area.y + area.h + 0.01, about);
            assert.ok(box.w >= 12 && box.h >= 12, about);
            assert.ok(!boxes.slice(i + 1).some((other) => overlap(box, other)), about);
          });
          const { box } = placed.pictures.find((p) => p.index === 0)!;
          const dpi = (cropToFill(size, box).w / box.w) * 25.4;
          assert.ok(dpi > 148, `${Math.round(dpi)} dpi ${about}`);
        }
      }
    }
  }
});

test('a larger month begins on its own page, and pages come in fours', () => {
  for (let count = 1; count <= 60; count++) {
    const months = year(count).map((m) => `${new Date(m.capturedAt).getMonth() + 1}月`);
    const slots = planSlots(months);
    assert.equal(slots.length, count);
    assert.equal(pagesOfBook(slots) % 4, 0);
    if (count >= 12) assert.equal(notePages(slots), 0);
    let halves = 0;
    slots.forEach((slot, i) => {
      if (slot.kind === 'half') assert.equal(slot.position, halves++ % 2);
      else assert.equal(halves % 2, 0, 'a full page follows a page that is full');
      const starts = months[i] !== months[i - 1];
      const big = months.filter((m) => m === months[i]).length >= 3;
      assert.equal(slot.kind === 'full' && slot.opensMonth, starts && big);
    });
    assert.equal(halves % 2, 0);
  }
});

test('the first choice covers every month and prefers what someone wrote about', () => {
  const busy = Array.from({ length: 100 }, (_, i) =>
    moment(`a${i}`, `2026-08-${String(1 + (i % 28)).padStart(2, '0')}`, {
      caption: i % 10 === 0 ? '海で' : '新しい思い出を追加しました。',
    }),
  );
  const quiet = [moment('b', '2026-02-03'), moment('c', '2026-05-05')];
  const chosen = firstChoice([...quiet, ...busy], 20);
  assert.equal(chosen.size, 20);
  assert.ok(chosen.has('b') && chosen.has('c'));
  for (const m of busy) if (captionOf(m)) assert.ok(chosen.has(m.id));
  assert.equal(firstChoice(quiet, 20).size, 2);
});

test('a year holds its own moments, of the people asked for, oldest first', () => {
  const all = [
    moment('new', '2026-12-31'),
    moment('old', '2026-01-01', { people: ['taro'] }),
    moment('before', '2025-12-31'),
  ];
  assert.deepEqual(momentsOfYear(all, 2026, []).map((m) => m.id), ['old', 'new']);
  assert.deepEqual(momentsOfYear(all, 2026, ['taro']).map((m) => m.id), ['old']);
  assert.equal(firstYear([2027, 2026], new Date(2027, 0, 5)), 2026);
  assert.equal(firstYear([2027, 2026], new Date(2027, 10, 5)), 2027);
  assert.equal(firstYear([2024], new Date(2027, 10, 5)), 2024);
});

type FakePictures = Pictures & { fromPreview: boolean };

function tools(load: (m: MomentItem) => Partial<FakePictures> = () => ({})) {
  let open = 0;
  const encoded: number[] = [];
  const fake: BookTools<FakePictures> = {
    font: parseFont(fontBytes),
    load: async (m) => {
      const pictures = {
        size: { w: 1080, h: 1920 },
        count: 3,
        main: 1,
        isVideo: true,
        fromPreview: false,
        ...load(m),
      };
      open++;
      assert.equal(open, 1, 'one video at a time');
      return pictures;
    },
    encode: async (_, index) => {
      encoded.push(index);
      return { blob: new Blob([`JPEG${index}`]), width: 10, height: 10 };
    },
    release: () => void open--,
    drawLetter: async () => ({ blob: new Blob(['LETTER']), width: 10, height: 10 }),
  };
  return { fake, encoded, stillOpen: () => open };
}

const plan = (moments: MomentItem[]): BookPlan => ({
  title: '2026年のおもいで',
  familyName: '見本家',
  moments,
  coverId: moments[0].id,
  picks: new Map(),
  namesOf: () => ['はなこ'],
  madeOn: new Date(2027, 0, 5),
});
const run = (signal = new AbortController().signal) => ({ signal, onProgress: () => undefined });

test('the PDF is sound: every object is where its table says, and pages are counted', async () => {
  const moments = year(20);
  moments[3].caption = 'はじめての花火 🎆';
  const book = await makeBook(plan(moments), tools().fake, run());
  const pdf = Buffer.from(await book.pdf.arrayBuffer()).toString('latin1');
  const xref = Number(/startxref\n(\d+)\n%%EOF\n$/.exec(pdf)![1]);
  const [head, ...rows] = pdf.slice(xref).split('\n').slice(1);
  const count = Number(head.split(' ')[1]);
  assert.ok(count > 50);
  for (let id = 1; id < count; id++) {
    const at = Number(rows[id].slice(0, 10));
    assert.ok(pdf.startsWith(`${id} 0 obj\n`, at), `object ${id}`);
  }
  assert.equal(pdf.match(/\/Type \/Page /g)!.length, book.pages);
  assert.equal(book.pages % 4, 0);
  assert.ok(pdf.includes('LETTER'));
  assert.deepEqual([book.soft, book.missing], [[], []]);
});

test('a moment that cannot be read keeps its place, with words only', async () => {
  const moments = year(12);
  const { fake, stillOpen } = tools((m) => {
    if (m.id === 'm4') throw new Error('gone');
    return m.id === 'm5' ? { count: 1, main: 0, fromPreview: true } : {};
  });
  const book = await makeBook(plan(moments), fake, run());
  assert.deepEqual(book.missing.map((m) => m.id), ['m4']);
  assert.deepEqual(book.soft.map((m) => m.id), ['m5']);
  assert.equal(book.pages, pagesOfBook(planSlots(moments.map((_, i) => `${i + 1}月`))));
  assert.equal(stillOpen(), 0);
});

test('without the album, or when stopped, there is no book', async () => {
  const offline = tools(() => {
    throw new Error('offline');
  });
  await assert.rejects(makeBook(plan(year(12)), offline.fake, run()), /offline/);

  const stop = new AbortController();
  const { fake } = tools((m) => {
    if (m.id === 'm2') stop.abort();
    return {};
  });
  await assert.rejects(makeBook(plan(year(12)), fake, run(stop.signal)), { name: 'AbortError' });
});

test('the code fills its box, large enough for a phone to read', () => {
  const box = { x: 100, y: 50, w: 20, h: 20 };
  const link = `https://album.example.com/?moment=m-${'0'.repeat(32)}`;
  const squares = qrBoxes(link, box);
  assert.equal(Math.min(...squares.map((s) => s.x)), 100);
  assert.ok(Math.abs(Math.max(...squares.map((s) => s.x + s.w)) - 120) < 0.01);
  assert.ok(Math.min(...squares.map((s) => s.w)) > 0.4);
});
