import type { Place } from '../types';
import { Icon } from './Icon';

interface PlaceButtonProps {
  place: Place;
  onClick: () => void;
  className: string;
}

/** Where a photo was taken. Opens the map. */
export function PlaceButton({ place, onClick, className }: PlaceButtonProps) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={`${place.name}で撮影。地図を見る`}
      className={`h-11 inline-flex items-center gap-gutter-xs rounded-full font-label text-label-md transition-colors focus-visible:outline-none focus-visible:ring-2 ${className}`}
    >
      <Icon name="location_on" size={18} />
      <span className="truncate">{place.name}</span>
    </button>
  );
}
