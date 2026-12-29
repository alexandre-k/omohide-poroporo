import type { Place } from '../types';

/** A map in public/maps, and the part of the earth on it (see server/places/build.py). */
interface FlatMap {
  url: string;
  west: number;
  east: number;
  south: number;
  north: number;
  /** Width by height. */
  shape: number;
}

const JAPAN: FlatMap = {
  url: '/maps/japan.svg',
  west: 122.5,
  east: 148.5,
  south: 24,
  north: 46,
  shape: 800 / 837,
};
const WORLD: FlatMap = {
  url: '/maps/world.svg',
  west: -180,
  east: 180,
  south: -58,
  north: 84,
  shape: 800 / 394,
};

export interface MapView {
  url: string;
  /** The size of the map, in widths of the window it is seen through. */
  zoom: number;
  /** Where the map starts and where the pin is, both as a share of the window. */
  left: number;
  top: number;
  pinLeft: number;
  pinTop: number;
}

/** The part of the map around a place, through a window of this shape (width by height). */
export function mapAround(place: Place, window: number): MapView {
  const { latitude, longitude, name } = place;
  // Abroad, the country comes first. In Japan it is a prefecture.
  const inJapan = /^(北海道|東京都|京都府|大阪府|..県|...県)( |$)/.test(name);
  const map = inJapan ? JAPAN : WORLD;
  const zoom = inJapan ? 2.2 : 1.6;
  const along = (longitude - map.west) / (map.east - map.west);
  const down = (map.north - latitude) / (map.north - map.south);

  // In the middle, unless the map would end inside the window.
  const height = (zoom / map.shape) * window;
  const start = (share: number, size: number) =>
    Math.min(0, Math.max(1 - size, 0.5 - share * size));
  const left = start(along, zoom);
  const top = start(down, height);
  return {
    url: map.url,
    zoom,
    left,
    top,
    pinLeft: left + along * zoom,
    pinTop: top + down * height,
  };
}
