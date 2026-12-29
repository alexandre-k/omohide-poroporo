import { useState } from 'react';
import type { DeleteRequest } from '../types';
import { Dialog } from './Dialog';

interface ConfirmDeleteModalProps {
  request: DeleteRequest;
  onClose: () => void;
}

/** The only way to delete anything: every delete button opens this first. */
export function ConfirmDeleteModal({ request, onClose }: ConfirmDeleteModalProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleConfirm = async () => {
    setBusy(true);
    setError(null);
    try {
      await request.run();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : '削除できませんでした。');
      setBusy(false);
    }
  };

  return (
    <Dialog titleId="confirm-delete-title" busy={busy} onClose={onClose}>
      <h2
        id="confirm-delete-title"
        className="font-headline text-headline-sm text-light-on-surface text-pretty"
      >
        {request.title}
      </h2>

      <ul className="flex flex-col gap-gutter-sm font-body text-body-md text-light-on-surface-variant">
        {request.details.map((line) => (
          <li key={line} className="flex gap-gutter-sm text-pretty">
            <span aria-hidden="true">・</span>
            <span>{line}</span>
          </li>
        ))}
      </ul>

      {error && (
        <p role="alert" className="font-body text-body-md text-light-error text-pretty">
          {error}
        </p>
      )}

      <div className="flex gap-gutter-sm">
        <button
          type="button"
          data-autofocus
          disabled={busy}
          onClick={onClose}
          className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:border-light-primary disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          キャンセル
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleConfirm()}
          className={`flex-1 px-gutter-lg py-gutter-md rounded-full font-label text-label-lg disabled:opacity-60 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-offset-2 ${
            request.harmless
              ? 'bg-light-primary text-light-on-primary hover:bg-light-primary-container focus-visible:ring-light-primary'
              : 'bg-light-error text-light-on-error hover:bg-light-on-error-container focus-visible:ring-light-error'
          }`}
        >
          {busy ? (request.busyLabel ?? '削除中...') : request.confirmLabel}
        </button>
      </div>
    </Dialog>
  );
}
