import type { FamilyMember } from '../types';
import { SafeImage } from './SafeImage';

interface PersonChipProps {
  member: FamilyMember;
  active: boolean;
  /** How many of the picked files they are in. */
  count?: number;
  onClick: () => void;
}

export function PersonChip({ member, active, count, onClick }: PersonChipProps) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`shrink-0 inline-flex items-center gap-gutter-sm h-11 pl-1.5 pr-gutter-lg rounded-full border transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
        active
          ? 'bg-light-primary text-light-on-primary border-light-primary'
          : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:bg-light-surface-container'
      }`}
    >
      <SafeImage
        src={member.avatar}
        alt=""
        fallbackLabel={member.shortName.slice(0, 1)}
        className="w-8 h-8 rounded-full object-cover overflow-hidden"
      />
      <span className="font-label text-label-lg">{member.shortName}</span>
      {count !== undefined && count > 0 && (
        <span className="font-mono text-mono-sm tabular-nums">{count}</span>
      )}
    </button>
  );
}
