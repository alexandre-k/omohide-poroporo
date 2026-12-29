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
      className={`tap w-12 h-7 rounded-full p-gutter-xs flex items-center transition-colors shrink-0 disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2 ${
        checked ? 'bg-light-primary justify-end' : 'bg-light-outline justify-start'
      }`}
    >
      <span className="w-5 h-5 rounded-full bg-light-on-primary block" />
    </button>
  );
}
