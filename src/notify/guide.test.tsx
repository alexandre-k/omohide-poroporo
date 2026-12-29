import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { NotifyInvitation, NotifySetting } from './NotifyCards';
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
      renderToStaticMarkup(<NotifySetting notify={notify({ place, state })} />),
    ]),
  );
  pages.push(renderToStaticMarkup(<NotifyInvitation notify={notify({})} />));
  pages.push(renderToStaticMarkup(<SavedAlbumLogin onSignedIn={() => undefined} />));
  for (const page of pages) {
    const text = page.replace(/<[^>]*>/g, ' ');
    assert.doesNotMatch(text, /プッシュ|push|ntfy|Webアプリ|PWA|サーバー|LINE通知/i);
  }
});

test('the invitation goes away for good, the setting stays', () => {
  const declined = notify({ invited: false });
  assert.equal(renderToStaticMarkup(<NotifyInvitation notify={declined} />), '');
  assert.match(renderToStaticMarkup(<NotifySetting notify={declined} />), /はじめる/);
});

test('a number may be typed in any width and with a gap', () => {
  assert.equal(toDigits('０１２ 345'), '012345');
});
