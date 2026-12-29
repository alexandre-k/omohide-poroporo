interface SwitchProps {
  checked: boolean;
  label: string;
  disabled?: boolean;
  onToggle: () => void;
}

export function Switch({ checked, label, disabled = false, onToggle }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={onToggle}
      className={`w-11 h-6 rounded-full p-gutter-xs flex items-center transition-colors shrink-0 disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
        checked ? 'bg-light-primary justify-end' : 'bg-light-outline-variant justify-start'
      }`}
    >
      <span className="w-4 h-4 rounded-full bg-light-on-primary block" />
    </button>
  );
}
