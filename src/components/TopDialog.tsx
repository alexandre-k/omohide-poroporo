import { useLayoutEffect, useRef, type ReactNode } from 'react';

interface TopDialogProps {
  labelledBy: string;
  /** Something is under way that closing by accident would hide. */
  busy?: boolean;
  onClose: () => void;
  children: ReactNode;
}

/**
 * Opens above everything on screen, whatever its z-index, and above dialogs opened earlier. The
 * browser moves the focus in and back out, blocks what is below, and gives Escape to the topmost
 * dialog. Mount it to open, unmount it to close.
 */
export function TopDialog({ labelledBy, busy = false, onClose, children }: TopDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);

  useLayoutEffect(() => {
    const dialog = ref.current;
    document.querySelectorAll('video').forEach((video) => video.pause());
    dialog?.showModal();
    // Before the element goes, or the focus would not return to the button that opened it.
    return () => dialog?.close();
  }, []);

  return (
    <dialog
      ref={ref}
      aria-labelledby={labelledBy}
      onClose={onClose}
      onCancel={(e) => {
        if (busy) e.preventDefault();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
      className="fixed inset-0 w-full h-full max-w-none max-h-none bg-light-on-surface/40 backdrop:bg-transparent backdrop-blur-[2px] flex items-end sm:items-center justify-center p-gutter-md"
    >
      {children}
    </dialog>
  );
}

/** For key handlers on `window`: keys belong to the open dialog, not to what is below it. */
export function isTopDialogOpen(): boolean {
  return document.querySelector('dialog[open]') !== null;
}
