import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findOffer, type OfferFacts } from './offer';

const NOTHING = { onScreen: false, onTimeline: false };
const EVERYWHERE = { onScreen: true, onTimeline: true };

const offer = (more: Partial<OfferFacts>) =>
  findOffer({
    place: { kind: 'here', onApple: false },
    state: 'off',
    lost: false,
    receiving: false,
    declined: false,
    ...more,
  });

test('it is offered until it is set up', () => {
  assert.deepEqual(offer({}), EVERYWHERE);
  assert.deepEqual(offer({ state: 'on' }), NOTHING);
  // In Safari, while the album on the home screen of the same phone has them.
  assert.deepEqual(offer({ place: { kind: 'save', via: 'more' }, receiving: true }), NOTHING);
});

test('a "no" keeps it off the timeline only', () => {
  assert.deepEqual(offer({ declined: true }), { onScreen: true, onTimeline: false });
});

test('it comes back when the device loses its notifications', () => {
  // The server may not have noticed yet, and "no" was said before turning them on.
  const lost = { lost: true, receiving: true, declined: true };
  assert.deepEqual(offer({ ...lost, state: 'blocked' }), EVERYWHERE);
  assert.deepEqual(offer({ ...lost, state: 'off' }), EVERYWHERE);
});

test('nothing is offered where nothing can be done', () => {
  assert.deepEqual(offer({ place: { kind: 'none' }, lost: true }), NOTHING);
});
