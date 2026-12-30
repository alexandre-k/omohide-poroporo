import type { Order, Selection } from './items';

export const STYLES = [
  { id: 'wood', label: '木枠' },
  { id: 'terracotta', label: 'テラコッタ' },
  { id: 'linen', label: 'リネン' },
] as const;
export const PHOTO_SECONDS = [3, 5, 10] as const;
export const ORDERS: ReadonlyArray<{ id: Order; label: string }> = [
  { id: 'newest', label: '新しい順' },
  { id: 'oldest', label: '古い順' },
  { id: 'mixed', label: 'まぜる' },
];

/** How the frame looks and what it shows. Every tablet and phone keeps its own. */
export interface FrameSettings extends Selection {
  style: (typeof STYLES)[number]['id'];
  photoSeconds: (typeof PHOTO_SECONDS)[number];
  clock: boolean;
  sound: boolean;
  order: Order;
}

const DEFAULTS: FrameSettings = {
  style: 'wood',
  photoSeconds: 5,
  clock: true,
  sound: true,
  order: 'newest',
  person: null,
  year: null,
};

const KEY = 'omohide.frame';

/** What is missing, or no longer a choice, is as it was at first. */
export function readSettings(): FrameSettings {
  let kept: Record<string, unknown> = {};
  try {
    kept = Object(JSON.parse(localStorage.getItem(KEY) ?? '{}'));
  } catch {
    // Private browsing, or something else wrote there.
  }
  const text = (value: unknown) => (typeof value === 'string' ? value : null);
  return {
    style: STYLES.find(({ id }) => id === kept.style)?.id ?? DEFAULTS.style,
    photoSeconds: PHOTO_SECONDS.find((s) => s === kept.photoSeconds) ?? DEFAULTS.photoSeconds,
    clock: kept.clock !== false,
    sound: kept.sound !== false,
    order: ORDERS.find(({ id }) => id === kept.order)?.id ?? DEFAULTS.order,
    person: text(kept.person),
    year: text(kept.year),
  };
}

export function keepSettings(change: Partial<FrameSettings>): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ ...readSettings(), ...change }));
  } catch {
    // They hold until the frame closes.
  }
}
