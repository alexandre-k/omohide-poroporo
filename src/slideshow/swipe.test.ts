import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import type { Step } from './player';
import { Swipe } from './swipe';

const WIDTH = 1000;

const slide = (name: string) => ({
  name,
  style: { transform: '', transition: '' },
  dataset: {} as { swipe?: string },
  offsetWidth: WIDTH,
});
type FakeSlide = ReturnType<typeof slide>;

let shown: FakeSlide;
let other: FakeSlide;
let alone: boolean;
let calls: string[];
let swipe: Swipe;

beforeEach(() => {
  shown = slide('shown');
  other = slide('other');
  alone = false;
  calls = [];
  swipe = new Swipe({ clientWidth: WIDTH } as HTMLElement, {
    current: () => shown as unknown as HTMLElement,
    bringUp: (step: Step) => {
      calls.push(`bring up ${step}`);
      return alone ? null : (other as unknown as HTMLElement);
    },
    go: (step: Step) => {
      calls.push(`go ${step}`);
      [shown, other] = [other, shown];
    },
    letGo: () => calls.push('let go'),
  });
});

const at = (x: number, y = 0, timeStamp = 0, over: Partial<PointerEvent> = {}) =>
  ({ clientX: x, clientY: y, timeStamp, pointerId: 1, isPrimary: true, button: 0, ...over }) as PointerEvent;

test('to the left brings the next one along, and far enough changes to it', () => {
  swipe.down(at(500));
  swipe.move(at(400, 5, 500));
  assert.equal(shown.style.transform, 'translateX(-100px)');
  assert.equal(other.style.transform, 'translateX(900px)');
  swipe.up(at(300, 5, 1000));
  assert.deepEqual(calls, ['bring up 1', 'go 1']);
  assert.equal(shown.name, 'other');
  assert.equal(shown.style.transform, 'translateX(0px)');
  assert.equal(other.style.transform, 'translateX(-1000px)');
  swipe.settle();
  assert.deepEqual([shown, other].map((s) => [s.style.transform, s.dataset.swipe]), [
    ['', undefined],
    ['', undefined],
  ]);
});

test('to the right goes back', () => {
  swipe.down(at(100));
  swipe.move(at(200));
  assert.equal(other.style.transform, 'translateX(-900px)');
  swipe.up(at(500, 0, 1000));
  assert.deepEqual(calls, ['bring up -1', 'go -1']);
});

test('a short pull comes back, a short flick does not', () => {
  swipe.down(at(500));
  swipe.move(at(450, 0, 500));
  swipe.up(at(450, 0, 1000));
  assert.deepEqual(calls, ['bring up 1', 'let go']);
  swipe.settle();

  calls = [];
  swipe.down(at(500, 0, 2000));
  swipe.move(at(440, 0, 2060));
  swipe.up(at(420, 0, 2100));
  assert.deepEqual(calls, ['bring up 1', 'go 1']);
});

test('a finger that changes its mind gets the other neighbour', () => {
  swipe.down(at(500));
  swipe.move(at(450));
  swipe.move(at(600));
  assert.deepEqual(calls, ['bring up 1', 'bring up -1']);
  assert.equal(other.style.transform, 'translateX(-900px)');
});

test('a tap, or a finger that moves up, leaves the picture alone', () => {
  swipe.down(at(500, 500));
  swipe.move(at(505, 503));
  swipe.up(at(505, 503));
  assert.equal(swipe.tookClick(), false);
  swipe.down(at(500, 500));
  swipe.move(at(520, 400));
  swipe.move(at(200, 400));
  swipe.up(at(200, 400));
  assert.deepEqual(calls, []);
});

test('the click at the end of a swipe is not a tap, the next one is', () => {
  swipe.down(at(500));
  swipe.move(at(300));
  swipe.up(at(300));
  assert.equal(swipe.tookClick(), true);
  assert.equal(swipe.tookClick(), false);
});

test('a second finger is for zooming', () => {
  swipe.down(at(500));
  swipe.move(at(400));
  swipe.down(at(600, 0, 0, { isPrimary: false, pointerId: 2 }));
  assert.deepEqual(calls, ['bring up 1', 'let go']);
  swipe.move(at(100));
  assert.equal(shown.name, 'shown');
});

test('the only picture gives way a little and comes back', () => {
  alone = true;
  swipe.down(at(500));
  swipe.move(at(300));
  assert.equal(shown.style.transform, 'translateX(-50px)');
  swipe.up(at(100));
  assert.deepEqual(calls, ['bring up 1', 'let go']);
});
