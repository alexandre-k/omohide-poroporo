import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { buildOf, isNewVersionOut } from './newVersion';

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
  assert.equal(await isNewVersionOut('/assets/index-old.js'), true);
  assert.equal(await isNewVersionOut('/assets/index-new.js'), false);
  assert.deepEqual(asked[0], ['/', { cache: 'no-store' }]);
});

test('a page that cannot tell stays as it is', async () => {
  serve(() => new Response(page('index-new'), { status: 502 }));
  assert.equal(await isNewVersionOut('/assets/index-old.js'), false);
  serve(() => new Response('<h1>Wi-Fiにログイン</h1>'));
  assert.equal(await isNewVersionOut('/assets/index-old.js'), false);
  serve(() => {
    throw new TypeError('offline');
  });
  assert.equal(await isNewVersionOut('/assets/index-old.js'), false);
  // The development server has no builds.
  const asked = serve(() => new Response(page('index-new')));
  assert.equal(await isNewVersionOut(null), false);
  assert.equal(asked.length, 0);
});
