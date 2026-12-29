import { useEffect, useRef, useState } from 'react';
import { useFamily } from '../family';
import type { MomentItem } from '../types';
import { Icon } from './Icon';

interface MomentMenuProps {
  moment: MomentItem;
  onSave: () => void;
  onShowDetails: () => void;
  onEdit: () => void;
  onDelete: () => void;
  /** Only where one photo is open. */
  onFrame?: () => void;
  /** The look of the "…" button, which sits on cards and on the dark full-screen view. */
  buttonClassName: string;
  iconSize: number;
}

/** What can be done with one post, behind a "…" so that the photo stays uncluttered. */
export function MomentMenu({
  moment,
  onSave,
  onShowDetails,
  onEdit,
  onDelete,
  onFrame,
  buttonClassName,
  iconSize,
}: MomentMenuProps) {
  const { canChange } = useFamily();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (!open) return;
    rootRef.current?.querySelector<HTMLElement>('[role=menuitem]')?.focus();
    const handlePointer = (e: Event) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', handlePointer);
    return () => document.removeEventListener('pointerdown', handlePointer);
  }, [open]);

  const actions = [
    ...(onFrame
      ? [{ icon: 'filter_frames', label: 'フォトフレームで飾る', run: onFrame, danger: false }]
      : []),
    { icon: 'info', label: '撮影情報', run: onShowDetails, danger: false },
    { icon: 'download', label: '保存', run: onSave, danger: false },
    ...(canChange(moment.authorId)
      ? [
          { icon: 'edit', label: '編集', run: onEdit, danger: false },
          { icon: 'delete', label: '削除', run: onDelete, danger: true },
        ]
      : []),
  ];

  const close = () => {
    setOpen(false);
    buttonRef.current?.focus();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (!open) return;
    // The full-screen view listens for the same keys.
    e.nativeEvent.stopPropagation();
    if (e.key === 'Escape') {
      close();
    } else if (e.key === 'Tab') {
      setOpen(false);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const items = [...(rootRef.current?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? [])];
      const step = e.key === 'ArrowDown' ? 1 : -1;
      const index = items.indexOf(document.activeElement as HTMLElement);
      items[(index + step + items.length) % items.length]?.focus();
    }
  };

  return (
    <div ref={rootRef} className="relative shrink-0" onKeyDown={handleKeyDown}>
      <button
        ref={buttonRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="この思い出のメニュー"
        onClick={() => setOpen((prev) => !prev)}
        className={buttonClassName}
      >
        <Icon name="more_horiz" size={iconSize} />
      </button>
      {open && (
        <div
          role="menu"
          className="absolute right-0 top-full mt-gutter-xs z-20 min-w-40 py-gutter-xs rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg flex flex-col"
        >
          {actions.map((action) => (
            <button
              key={action.label}
              type="button"
              role="menuitem"
              tabIndex={-1}
              onClick={() => {
                close();
                action.run();
              }}
              className={`w-full flex items-center gap-gutter-md px-gutter-lg py-gutter-md text-left font-label text-label-lg whitespace-nowrap hover:bg-light-surface-container-low focus:outline-none focus-visible:bg-light-surface-container transition-colors ${
                action.danger ? 'text-light-error' : 'text-light-on-surface'
              }`}
            >
              <Icon name={action.icon} size={20} />
              <span>{action.label}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
