import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { SharedView, type SharedState } from './SharedPage';
import { countLabel, lastDayLabel, type SharedMoment } from './sharedLink';

const page = (state: SharedState) =>
  renderToStaticMarkup(<SharedView state={state} onRetry={() => undefined} />);
const moment = (type: 'photo' | 'video', id: string): SharedMoment => ({
  type,
  image_url: `/api/media/${id}?share=t&variant=thumb`,
  media_url: `/api/media/${id}?share=t`,
});
// The last second of January 28 in Japan.
const END = Date.UTC(2027, 0, 28, 14, 59, 59) / 1000;

test('a visitor sees every shared photo and until when', () => {
  const moments = [moment('photo', 'a'), moment('video', 'b')];
  const html = page({ step: 'open', shared: { expires_at: END, moments } });
  assert.match(html, /写真1枚・動画1本/);
  assert.match(html, /1月28日まで見られます/);
  assert.equal(html.match(/<img /g)?.length, 2);
  assert.match(html, /src="\/api\/media\/b\?share=t&amp;variant=thumb"/);
  // Only pictures and buttons: nothing leads into the album.
  assert.doesNotMatch(html, /<a |ログイン|家族/);
});

test('a visitor is told what is wrong with a link', () => {
  const closed = page({ step: 'closed', message: 'このリンクの期限が切れました。' });
  assert.match(closed, /このリンクの期限が切れました。/);
  assert.match(closed, /リンクを送ってくれた人/);
  assert.doesNotMatch(closed, /<button/);

  assert.match(page({ step: 'open', shared: { expires_at: END, moments: [] } }), /もう写真がありません/);
  assert.match(page({ step: 'failed' }), /<button.*もう一度読み込む/);
});

test('counts and dates read naturally', () => {
  const photo = { type: 'photo' } as const;
  const video = { type: 'video' } as const;
  assert.equal(countLabel([photo, photo]), '写真2枚');
  assert.equal(countLabel([video]), '動画1本');
  assert.equal(countLabel([photo, video, photo]), '写真2枚・動画1本');
  assert.equal(lastDayLabel(END), '1月28日');
  assert.equal(lastDayLabel(END + 1), '1月29日');
});
