import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { api } from '../api/client';
import { SharedView, type SharedState } from './SharedPage';
import { itemsLabel, endLabel, type SharedMoment } from './sharedLink';

const page = (state: SharedState) =>
  renderToStaticMarkup(<SharedView state={state} onRetry={() => undefined} onJoin={() => undefined} />);
const moment = (type: 'photo' | 'video', id: string): SharedMoment => ({
  type,
  image_url: `/api/media/${id}?share=t&variant=thumb`,
  media_url: `/api/media/${id}?share=t`,
});
// In Japan it is the next day already.
const END = Date.UTC(2027, 0, 27, 15, 5, 59) / 1000;

test('a visitor sees every shared photo and until when', () => {
  const moments = [moment('photo', 'a'), moment('video', 'b')];
  const html = page({ step: 'open', shared: { expires_at: END, moments } });
  assert.match(html, /写真1枚と動画1本/);
  assert.match(html, /1月28日 00:05まで見られます/);
  assert.equal(html.match(/<img /g)?.length, 2);
  assert.match(html, /src="\/api\/media\/b\?share=t&amp;variant=thumb"/);
  // Only pictures and buttons: nothing leads into the album.
  assert.doesNotMatch(html, /<a /);
});

test('a visitor logs in first, and is told when that did not work', () => {
  const url = api.lineLoginUrl('a-b_c');
  assert.equal(url, '/api/auth/line/start?share=a-b_c');
  const first = page({ step: 'login', url, failed: false });
  assert.match(first, /href="\/api\/auth\/line\/start\?share=a-b_c"/);
  assert.match(first, /LINEでログインしてください/);
  assert.doesNotMatch(first, /ログインできませんでした|<img /);
  assert.match(page({ step: 'login', url, failed: true }), /ログインできませんでした/);
});

test('someone who has not joined the album sees no photo, and how to join', () => {
  const html = page({ step: 'join' });
  assert.match(html, /家族だけが見られます/);
  assert.match(html, /<button.*招待コードを入力する/);
  assert.doesNotMatch(html, /<img |<a /);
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
  assert.equal(itemsLabel([photo, photo]), '写真2枚');
  assert.equal(itemsLabel([video]), '動画1本');
  assert.equal(itemsLabel([photo, video, photo]), '写真2枚と動画1本');
  assert.equal(endLabel(END), '1月28日 00:05');
  assert.equal(endLabel(END - 6 * 60), '1月27日 23:59');
});
