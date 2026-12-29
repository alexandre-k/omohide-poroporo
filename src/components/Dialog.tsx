import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { TopDialog } from './TopDialog';

interface DialogProps {
  titleId: string;
  busy?: boolean;
  onClose: () => void;
  children: ReactNode;
}

/** The white sheet for a question or a small form. */
export function Dialog({ titleId, busy, onClose, children }: DialogProps) {
  const panelRef = useRef<HTMLDivElement | null>(null);

  // The browser would pick the first field, and a phone would cover the sheet with its keyboard.
  useLayoutEffect(() => {
    const panel = panelRef.current;
    (panel?.querySelector<HTMLElement>('[data-autofocus]') ?? panel)?.focus();
  }, []);

  return (
    <TopDialog labelledBy={titleId} busy={busy} onClose={onClose}>
      <div
        ref={panelRef}
        tabIndex={-1}
        className="w-full max-w-md max-h-full overflow-y-auto bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-lg animate-sheet-up focus:outline-none"
      >
        {children}
      </div>
    </TopDialog>
  );
}
