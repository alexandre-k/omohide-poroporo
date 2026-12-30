import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { MomentItem } from '../types';
import { LightboxPhoto } from './LightboxPhoto';

const show = (screenUrl?: string) => {
  const moment = { id: 'm-1', title: '海', imageUrl: '/thumb', mediaUrl: '/full', screenUrl };
  return renderToStaticMarkup(<LightboxPhoto moment={moment as MomentItem} />);
};

test('the open photo is the copy for the screen, and the original where there is none', () => {
  assert.match(show('/screen'), /src="\/screen"/);
  assert.doesNotMatch(show('/screen'), /src="\/full"/);
  assert.match(show(), /src="\/full"/);
});
