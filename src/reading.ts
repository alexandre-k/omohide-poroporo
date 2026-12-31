/** Whether the name has letters that do not say how they are read, like kanji. The server asks the
 * same question (server/src/reading.rs). */
export function needsReading(name: string): boolean {
  return [...name.normalize('NFKC')].some(
    (c) =>
      /\p{Alphabetic}/u.test(c) && !/[\p{Script=Hiragana}\p{Script=Katakana}ー]/u.test(c),
  );
}
