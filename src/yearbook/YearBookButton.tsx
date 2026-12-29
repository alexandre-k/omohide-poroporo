import { useState, type ComponentType } from 'react';
import { Icon } from '../components/Icon';

interface DialogProps {
  onClose: () => void;
}

/** Everything else about the book is fetched when someone opens it for the first time. */
export function YearBookButton() {
  const [Dialog, setDialog] = useState<ComponentType<DialogProps> | null>(null);
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState(false);

  const handleOpen = async () => {
    setOpen(true);
    setFailed(false);
    if (Dialog) return;
    try {
      const { YearBookDialog } = await import('./YearBookDialog');
      setDialog(() => YearBookDialog);
    } catch {
      setOpen(false);
      setFailed(true);
    }
  };

  return (
    <div className="flex flex-col items-center gap-gutter-xs">
      <button
        type="button"
        onClick={() => void handleOpen()}
        className="inline-flex items-center gap-gutter-sm px-gutter-lg py-gutter-sm rounded-full bg-light-surface-container-lowest text-light-primary border border-light-outline-variant font-label text-label-lg hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
      >
        <Icon name="menu_book" size={20} />
        <span>一年のフォトブックをつくる</span>
      </button>
      {failed && (
        <p role="alert" className="font-body text-body-sm text-light-error text-center">
          開けませんでした。ページを読み込み直してから、もう一度お試しください。
        </p>
      )}
      {open && Dialog && <Dialog onClose={() => setOpen(false)} />}
    </div>
  );
}
