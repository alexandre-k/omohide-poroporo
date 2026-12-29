import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { mapMomentDto } from '../api/client';
import { NO_PREVIEW, previewStatus, type PreviewStatus } from './PreviewNote';
import { PreviewVideo } from './PreviewVideo';
import { SafeImage } from './SafeImage';

const show = (status: PreviewStatus) =>
  renderToStaticMarkup(<PreviewVideo src="/video" poster="/preview" status={status} />);

test('a preview that is being made says so, and the video can be played meanwhile', () => {
  const html = show('making');
  assert.match(html, /プレビューを作成中です/);
  assert.match(html, /再生ボタンを押すと、すぐに見られます/);
  assert.match(html, /<video controls="" playsInline="" src="\/video">/);
  // Taps have to reach the play button.
  assert.match(html, /role="status" class="pointer-events-none/);
});

test('a preview that is ready shows without words', () => {
  const html = show('ready');
  assert.match(html, /poster="\/preview"/);
  assert.doesNotMatch(html, /status/);
});

test('one on its way is not said to be in the making', () => {
  const html = show('loading');
  assert.match(html, /poster="\/preview"/);
  assert.match(html, /読み込み中/);
  assert.doesNotMatch(html, /作成中/);
});

test('without anyone making it, nothing claims that it is coming', () => {
  for (const status of ['none', 'unreachable'] as const) {
    const html = show(status);
    assert.doesNotMatch(html, /作成中|読み込み中|poster/);
    assert.match(html, /再生ボタンを押すと見られます/);
  }
  assert.equal(previewStatus(null, 'failed'), 'none');
  assert.equal(previewStatus('/black', 'blank'), 'none');
  assert.equal(previewStatus('/lost', 'failed'), 'unreachable');
  assert.equal(previewStatus('/fine', 'ready'), 'ready');
});

test('a tile says when a video has no preview, and does not ask for one', () => {
  globalThis.window = { location: { origin: 'https://album.test' } } as typeof window;
  const dto = { captured_at: 1, created_at: 1, type: 'video', image_url: '/preview' };
  const tile = (has_preview: boolean) => {
    const { imageUrl } = mapMomentDto({ ...dto, has_preview } as Parameters<typeof mapMomentDto>[0]);
    return renderToStaticMarkup(<SafeImage src={imageUrl} alt="" missingText={NO_PREVIEW} />);
  };
  assert.match(tile(false), new RegExp(NO_PREVIEW));
  assert.doesNotMatch(tile(false), /<img/);
  assert.match(tile(true), /<img src="\/preview"/);
});
