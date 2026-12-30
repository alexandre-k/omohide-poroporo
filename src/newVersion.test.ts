import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { buildOf, findNewVersion, mayLoad } from './newVersion';

const page = (build: string) =>
  `<head><script type="module" crossorigin src="/assets/${build}.js"></script>
   <link rel="stylesheet" crossorigin href="/assets/index-CDfbkRwF.css"></head>`;

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

function serve(answer: () => Response) {
  const asked: unknown[] = [];
  globalThis.fetch = (async (url: unknown, init: unknown) => {
    asked.push([url, init]);
    return answer();
  }) as typeof fetch;
  return asked;
}

test('the build is read from the script, not from the stylesheet', () => {
  assert.equal(buildOf(page('index-a4J9_Z-D')), '/assets/index-a4J9_Z-D.js');
  assert.equal(buildOf('<script type="module" src="/src/main.tsx"></script>'), null);
});

test('another build on the server is a new version, and the browser may not answer from its cache', async () => {
  const asked = serve(() => new Response(page('index-new')));
  assert.equal(await findNewVersion('/assets/index-old.js'), '/assets/index-new.js');
  assert.equal(await findNewVersion('/assets/index-new.js'), null);
  assert.deepEqual(asked[0], ['/', { cache: 'no-store' }]);
});

test('a page that cannot tell stays as it is', async () => {
  serve(() => new Response(page('index-new'), { status: 502 }));
  assert.equal(await findNewVersion('/assets/index-old.js'), null);
  serve(() => new Response('<h1>Wi-Fiにログイン</h1>'));
  assert.equal(await findNewVersion('/assets/index-old.js'), null);
  serve(() => {
    throw new TypeError('offline');
  });
  assert.equal(await findNewVersion('/assets/index-old.js'), null);
  // The development server has no builds.
  const asked = serve(() => new Response(page('index-new')));
  assert.equal(await findNewVersion(null), null);
  assert.equal(asked.length, 0);
});

function keepIn(kept: Partial<Storage>) {
  Object.defineProperty(globalThis, 'sessionStorage', { value: kept, configurable: true });
}

test('two versions that answer in turn do not make the page load in a circle', () => {
  const kept = new Map<string, string>();
  keepIn({
    getItem: (key) => kept.get(key) ?? null,
    setItem: (key, value) => void kept.set(key, value),
  });
  const minute = 60_000;
  assert.equal(mayLoad('new', 0), true);
  assert.equal(mayLoad('old', 1000), true);
  assert.equal(mayLoad('new', 2000), false);
  assert.equal(mayLoad('old', 9 * minute), false);
  assert.equal(mayLoad('new', 11 * minute), true);
});

test('without a memory it does not load by itself', () => {
  keepIn({
    getItem: () => {
      throw new Error('blocked');
    },
  });
  assert.equal(mayLoad('new'), false);
});
