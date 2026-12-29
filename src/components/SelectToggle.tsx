import { Icon } from './Icon';

/** Starts choosing several photos, and ends it. */
export function SelectToggle({ active, onToggle }: { active: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onToggle}
      className={`shrink-0 inline-flex items-center gap-gutter-xs h-11 rounded-full font-label text-label-md transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
        active
          ? 'px-gutter-lg bg-light-primary text-light-on-primary'
          : 'px-gutter-md -mr-gutter-md text-light-primary hover:bg-light-surface-container-low'
      }`}
    >
      <Icon name="check_circle" size={20} filled={active} />
      <span>{active ? '完了' : '選択'}</span>
    </button>
  );
}
