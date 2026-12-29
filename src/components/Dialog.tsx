import { useEffect, useRef, type ReactNode } from 'react';

interface DialogProps {
  titleId: string;
  /** While true, neither Escape nor a click outside closes it. */
  busy?: boolean;
  role?: 'dialog' | 'alertdialog';
  onClose: () => void;
  children: ReactNode;
}

/** A sheet over everything else. Keeps the keyboard inside and gives the focus back at the end. */
export function Dialog({ titleId, busy = false, role = 'dialog', onClose, children }: DialogProps) {
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const before = document.activeElement;
    const panel = panelRef.current;
    (panel?.querySelector<HTMLElement>('[data-autofocus]') ?? panel)?.focus();
    return () => {
      if (before instanceof HTMLElement) before.focus();
    };
  }, []);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape' && !busy) onClose();
    if (e.key !== 'Tab') return;
    const stops = panelRef.current?.querySelectorAll<HTMLElement>(
      'button:not(:disabled), input:not(:disabled), textarea:not(:disabled)',
    );
    if (!stops?.length) return;
    const edge = e.shiftKey ? stops[0] : stops[stops.length - 1];
    const next = e.shiftKey ? stops[stops.length - 1] : stops[0];
    if (document.activeElement === edge || document.activeElement === panelRef.current) {
      e.preventDefault();
      next.focus();
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-light-on-surface/40 backdrop-blur-[2px] flex items-end sm:items-center justify-center p-gutter-md"
      onClick={busy ? undefined : onClose}
      onKeyDown={handleKeyDown}
    >
      <div
        ref={panelRef}
        role={role}
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="w-full max-w-md max-h-full overflow-y-auto bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-lg animate-sheet-up focus:outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {children}
      </div>
    </div>
  );
}
