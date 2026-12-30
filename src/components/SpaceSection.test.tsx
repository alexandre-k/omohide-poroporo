import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { SpaceLine } from './SpaceSection';

const GB = 1024 ** 3;
const show = (space: Partial<Parameters<typeof SpaceLine>[0]['space']>) =>
  renderToStaticMarkup(
    <SpaceLine
      space={{
        available: true,
        limit: 100 * GB,
        used: 43 * GB,
        trash: 0,
        album: 31 * GB,
        low: false,
        ...space,
      }}
    />,
  );

test('it says how much is used, and that the album is not all of it', () => {
  const html = show({});
  assert.ok(html.includes('100 GBのうち43 GBを使用中'));
  assert.ok(html.includes('アルバムの写真・動画は31 GB') && html.includes('Gmail'));
  assert.ok(!html.includes('残り') && !html.includes('ゴミ箱') && !html.includes('error'));
});

test('running out is clearer', () => {
  const html = show({ used: 97 * GB, low: true });
  assert.ok(html.includes('残り3 GBです') && html.includes('text-light-error'));
  assert.ok(show({ limit: 15 * GB, used: 40 * GB, low: true }).includes('空きがない'));
});

test('the trash is mentioned when emptying it helps', () => {
  assert.ok(!show({ trash: 2 * GB }).includes('ゴミ箱'));
  assert.ok(show({ trash: 12 * GB }).includes('ゴミ箱に12 GB'));
  assert.ok(show({ used: 97 * GB, low: true, trash: 2 * GB }).includes('ゴミ箱に2 GB'));
});

test('an account without a limit has no bar', () => {
  const html = show({ limit: null, trash: 50 * GB });
  assert.ok(html.includes('>43 GBを使用中'));
  assert.ok(!html.includes('width') && !html.includes('ゴミ箱'));
});

test('a video that Google did not count yet does not overfill the bar', () => {
  assert.ok(show({ used: 1 * GB, album: 3 * GB }).includes('アルバムの写真・動画は1 GB'));
  assert.ok(!show({ used: 120 * GB, low: true }).includes('width:120%'));
});
