import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';
import { ScreenCopies } from './screenCopy';
import { needsOriginal } from './screenSize';

const { location } = globalThis;
beforeEach(() => {
  Object.assign(globalThis, { location: new URL('https://album.test/') });
});
afterEach(() => {
  Object.assign(globalThis, { location });
});

const copy = new Blob(['copy'], { type: 'image/webp' });
const picture = (url: string, complete = true) =>
  ({ src: `https://album.test${url}`, complete }) as HTMLImageElement;

function phone(draw: () => Promise<Blob | null> = async () => copy) {
  const drawn: string[] = [];
  const stored: string[] = [];
  const copies = new ScreenCopies({
    draw: (from) => {
      drawn.push(from.src);
      return draw();
    },
    fromFile: async (file) => {
      drawn.push(file.name);
      if (file.name.endsWith('.heic')) throw new Error('unreadable');
      return copy;
    },
    store: async (id) => void stored.push(id),
  });
  return { copies, drawn, stored };
}

test('most screens show no more of a photo than the copy has', () => {
  for (const [name, width, height, ratio, original] of [
    ['a large iPhone', 440, 956, 3, false],
    ['an iPad', 820, 1180, 2, false],
    ['a television', 1920, 1080, 1, false],
    ['a 16-inch laptop', 1728, 1117, 2, true],
    ['a small laptop', 1280, 832, 2, false],
    ['a 13-inch iPad Pro', 1032, 1376, 2, true],
    ['a 4K screen', 3840, 2160, 1, true],
  ] as const) {
    assert.equal(needsOriginal({ width, height }, ratio), original, name);
  }
});

test('an original on the screen gives a copy once', async () => {
  const { copies, drawn, stored } = phone();
  const open = () => copies.fromScreen('m-1', '/api/media/m-1', picture('/api/media/m-1'));
  await open();
  await open();
  assert.equal(drawn.length, 1);
  assert.deepEqual(stored, ['m-1']);
});

test('a picture is never stored for another photo', async () => {
  const { copies, stored } = phone();
  await copies.fromScreen('m-1', '/api/media/m-1', picture('/api/media/m-2'));
  await copies.fromScreen('m-1', '/api/media/m-1', picture('/api/media/m-1', false));
  assert.deepEqual(stored, []);
  // It was not the photo's fault.
  await copies.fromScreen('m-1', '/api/media/m-1', picture('/api/media/m-1'));
  assert.deepEqual(stored, ['m-1']);
});

test('one at a time, and a small photo gets none', async () => {
  let finish: (copy: Blob | null) => void = () => undefined;
  const { copies, drawn, stored } = phone(() => new Promise((resolve) => (finish = resolve)));
  const first = copies.fromScreen('m-1', '/1', picture('/1'));
  await copies.fromScreen('m-2', '/2', picture('/2'));
  assert.equal(drawn.length, 1);
  finish(null);
  await first;
  assert.deepEqual(stored, []);
  const second = copies.fromScreen('m-2', '/2', picture('/2'));
  finish(copy);
  await second;
  assert.deepEqual(stored, ['m-2']);
});

test('posted photos get theirs one after the other, whatever happens to one of them', async () => {
  const { copies, drawn, stored } = phone();
  await Promise.all(
    ['1.jpg', '2.heic', '3.jpg'].map((name) => copies.fromFile(name, new File(['x'], name))),
  );
  assert.deepEqual(drawn, ['1.jpg', '2.heic', '3.jpg']);
  assert.deepEqual(stored, ['1.jpg', '3.jpg']);
  await copies.fromScreen('1.jpg', '/1', picture('/1'));
  assert.equal(stored.length, 2);
});
