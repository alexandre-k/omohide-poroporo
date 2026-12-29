import type { CSSProperties } from 'react';
import autumn from '../artwork/autumn.svg';
import birthday from '../artwork/birthday.svg';
import fireworks from '../artwork/fireworks.svg';
import sea from '../artwork/sea.svg';
import spring from '../artwork/spring.svg';
import winter from '../artwork/winter.svg';

interface Print {
  src: string;
  /** The drawing's own size, which keeps its place while it loads. */
  size: [width: number, height: number];
  /** Percent of the arrangement's width (left, width) and height (top). */
  left: number;
  top: number;
  width: number;
  /** Degrees. */
  tilt: number;
}

interface Arrangement {
  aspectRatio: string;
  prints: Print[];
}

// Later prints lie on top of earlier ones. The drawings are invented scenes: this artwork is
// shown before login, so it must never be made from the family's own photos.
export const ARRANGEMENTS = {
  album: {
    aspectRatio: '390 / 240',
    prints: [
      { src: winter, size: [220, 165], left: 1, top: 2, width: 40, tilt: -6 },
      { src: fireworks, size: [170, 210], left: 73, top: 0, width: 25, tilt: 6 },
      { src: birthday, size: [220, 165], left: 36, top: 0, width: 39, tilt: 2 },
      { src: autumn, size: [170, 210], left: 3, top: 46, width: 25, tilt: 5 },
      { src: sea, size: [170, 210], left: 67, top: 44, width: 26, tilt: -4 },
      { src: spring, size: [240, 180], left: 25, top: 45, width: 43, tilt: -3 },
    ],
  },
  trio: {
    aspectRatio: '240 / 104',
    prints: [
      { src: autumn, size: [170, 210], left: 6, top: 6, width: 30, tilt: -9 },
      { src: sea, size: [170, 210], left: 64, top: 6, width: 30, tilt: 9 },
      { src: birthday, size: [220, 165], left: 26, top: 10, width: 48, tilt: -2 },
    ],
  },
} satisfies Record<string, Arrangement>;

interface FamilyPrintsProps {
  arrangement: keyof typeof ARRANGEMENTS;
  className?: string;
}

/** A few drawn photo prints that drop onto the page one after another, then lie still. */
export function FamilyPrints({ arrangement, className = '' }: FamilyPrintsProps) {
  const { aspectRatio, prints } = ARRANGEMENTS[arrangement];
  return (
    <div aria-hidden="true" className={`relative ${className}`} style={{ aspectRatio }}>
      {prints.map((print, order) => (
        <div
          key={print.src}
          className="family-print absolute rounded-sm bg-white p-[1.2%]"
          style={
            {
              left: `${print.left}%`,
              top: `${print.top}%`,
              width: `${print.width}%`,
              '--print-tilt': `${print.tilt}deg`,
              '--print-order': order,
            } as CSSProperties
          }
        >
          <img
            src={print.src}
            alt=""
            width={print.size[0]}
            height={print.size[1]}
            draggable={false}
            className="block w-full h-auto rounded-[2px]"
          />
        </div>
      ))}
    </div>
  );
}
