import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { NotifyInvitation, NotifyOffer, NotifySetting } from './NotifyCards';
import { NotifyGuide } from './NotifyGuide';
import type { Place, SaveVia } from './place';
import { SavedAlbumLogin, toDigits } from './SavedAlbumLogin';
import type { Notify } from './useNotify';

(globalThis as { window?: unknown }).window ??= { location: { origin: 'https://album.test' } };

const PLACES: Place[] = [
  { kind: 'line' },
  ...(['page-menu', 'more', 'share-bottom', 'share-top'] as SaveVia[]).map(
    (via): Place => ({ kind: 'save', via }),
  ),
  { kind: 'here', onApple: true },
  { kind: 'here', onApple: false },
];

function notify(more: Partial<Notify>): Notify {
  return {
    place: { kind: 'line' },
    state: 'off',
    invited: true,
    offered: true,
    view: 'guide',
    open: () => undefined,
    close: () => undefined,
    decline: () => undefined,
    allow: async () => undefined,
    stop: async () => undefined,
    ...more,
  };
}

const guide = (more: Partial<Notify>) => renderToStaticMarkup(<NotifyGuide notify={notify(more)} />);
const count = (html: string, part: string) => html.split(part).length - 1;

test('the steps use the words of the iPhone, in the order they come', () => {
  const html = guide({ place: { kind: 'save', via: 'page-menu' } });
  const words = ['画面の左下', '共有', 'ホーム画面に追加', '追加</span>', 'ホーム画面にできた'];
  const found = words.map((word) => html.indexOf(word));
  assert.ok(found.every((at) => at > 0), String(found));
  assert.deepEqual(found, [...found].sort((a, b) => a - b));
  assert.equal(count(html, '<li '), 4);
  assert.equal(count(guide({ place: { kind: 'save', via: 'share-bottom' } }), '<li '), 3);
});

test('LINE is left through its own way out', () => {
  assert.match(guide({}), /href="\/\?guide=1&amp;openExternalBrowser=1"/);
});

test('nobody reads how a notification is sent, or a technical word', () => {
  const states = ['off', 'on', 'blocked'] as const;
  const pages = PLACES.flatMap((place) =>
    states.flatMap((state) => [
      guide({ place, state }),
      renderToStaticMarkup(<NotifyOffer notify={notify({ place, state })} />),
      renderToStaticMarkup(<NotifySetting notify={notify({ place, state, offered: false })} />),
    ]),
  );
  pages.push(renderToStaticMarkup(<NotifyInvitation notify={notify({})} />));
  pages.push(renderToStaticMarkup(<SavedAlbumLogin onSignedIn={() => undefined} />));
  for (const page of pages) {
    const text = page.replace(/<[^>]*>/g, ' ');
    assert.doesNotMatch(text, /プッシュ|push|ntfy|Webアプリ|PWA|サーバー|LINE通知/i);
  }
});

test('the invitation goes away for good, the offer on the notifications screen stays', () => {
  const declined = notify({ invited: false });
  assert.equal(renderToStaticMarkup(<NotifyInvitation notify={declined} />), '');
  assert.match(renderToStaticMarkup(<NotifyOffer notify={declined} />), /はじめる/);
  assert.equal(renderToStaticMarkup(<NotifySetting notify={declined} />), '');
});

test('once set up, only a small way to stop is left', () => {
  const on = notify({
    place: { kind: 'here', onApple: true },
    state: 'on',
    invited: false,
    offered: false,
  });
  assert.equal(renderToStaticMarkup(<NotifyInvitation notify={on} />), '');
  assert.equal(renderToStaticMarkup(<NotifyOffer notify={on} />), '');
  const setting = renderToStaticMarkup(<NotifySetting notify={on} />);
  assert.match(setting, /お知らせを止める/);
  assert.equal(count(setting, '<button'), 1);
});

test('Safari still shows the number for a saved album that is set up', () => {
  const safari = notify({ place: { kind: 'save', via: 'more' }, offered: false });
  assert.match(renderToStaticMarkup(<NotifySetting notify={safari} />), /番号を出す/);
});

test('a number may be typed in any width and with a gap', () => {
  assert.equal(toDigits('０１２ 345'), '012345');
});
