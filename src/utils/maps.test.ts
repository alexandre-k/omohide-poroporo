import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { mapAround } from './maps';

const WINDOW = 3 / 2;
const inside = (share: number) => share >= 0 && share <= 1;

test('a place in Japan is in the middle of the map of Japan', () => {
  const view = mapAround({ name: '長野県 軽井沢町', latitude: 36.35, longitude: 138.6 }, WINDOW);
  assert.equal(view.url, '/maps/japan.svg');
  assert.ok(Math.abs(view.pinLeft - 0.5) < 1e-9 && Math.abs(view.pinTop - 0.5) < 1e-9);
});

test('at the edge of the map, the pin moves and not the map out of its window', () => {
  for (const place of [
    { name: '沖縄県 与那国町', latitude: 24.46, longitude: 122.99 },
    { name: '北海道 稚内市', latitude: 45.41, longitude: 141.68 },
    { name: '東京都 小笠原村', latitude: 27.09, longitude: 142.19 },
    { name: 'ニュージーランド クライストチャーチ', latitude: -43.53, longitude: 172.63 },
    { name: 'アメリカ ホノルル', latitude: 21.3, longitude: -157.86 },
  ]) {
    const view = mapAround(place, WINDOW);
    assert.ok(inside(view.pinLeft) && inside(view.pinTop), place.name);
    assert.ok(view.left <= 0 && view.left + view.zoom >= 1, place.name);
    assert.ok(view.top <= 0, place.name);
  }
});

test('abroad it is the map of the world, also where a name looks like a prefecture', () => {
  for (const name of ['フランス パリ', '台湾 台北市', 'シンガポール']) {
    assert.equal(mapAround({ name, latitude: 1, longitude: 100 }, WINDOW).url, '/maps/world.svg');
  }
});

test('the maps have the shape that the pin counts on', () => {
  for (const [file, shape] of [
    ['japan', '800 837'],
    ['world', '800 394'],
  ]) {
    const svg = readFileSync(`public/maps/${file}.svg`, 'utf8');
    assert.ok(svg.includes(`viewBox="0 0 ${shape}"`));
  }
});
