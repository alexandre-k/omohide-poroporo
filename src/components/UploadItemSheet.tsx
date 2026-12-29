import { useEffect, useState } from 'react';
import { useFamily } from '../family';
import { longDate } from '../upload/labels';
import type { UploadItem, UploadQueue } from '../upload/queue';
import { Icon } from './Icon';
import { PersonChip } from './PersonChip';

interface UploadItemSheetProps {
  queue: UploadQueue;
  items: UploadItem[];
  item: UploadItem;
  sharedCaption: string;
  onOpen: (id: string) => void;
  onClose: () => void;
}

const roundButton =
  'inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-surface-container-low text-light-on-surface-variant hover:bg-light-surface-container disabled:opacity-30 transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';

/** One picked file up close: play it, say who is in it, give it its own comment. */
export function UploadItemSheet({
  queue,
  items,
  item,
  sharedCaption,
  onOpen,
  onClose,
}: UploadItemSheetProps) {
  const { members } = useFamily();
  const index = items.findIndex((i) => i.id === item.id);
  const previous = items[index - 1];
  const next = items[index + 1];

  // Only the open file is loaded in full. Phones cannot hold a hundred of them.
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    const created = URL.createObjectURL(item.file);
    setUrl(created);
    return () => URL.revokeObjectURL(created);
  }, [item.file]);

  useEffect(() => {
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [onClose]);

  const remove = () => {
    const neighbour = next ?? previous;
    queue.remove(item.id);
    if (neighbour) onOpen(neighbour.id);
    else onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="upload-item-title"
      className="fixed inset-0 z-50 bg-light-on-surface/40 backdrop-blur-[2px] flex items-end sm:items-center justify-center sm:p-gutter-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-md max-h-[94dvh] overflow-y-auto overscroll-contain bg-light-surface-container-lowest border border-light-outline-variant rounded-t-lg sm:rounded-lg p-gutter-lg pb-gutter-xl shadow-xl flex flex-col gap-gutter-md animate-sheet-up"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between gap-gutter-sm">
          <button
            type="button"
            onClick={() => previous && onOpen(previous.id)}
            disabled={!previous}
            aria-label="前へ"
            className={roundButton}
          >
            <Icon name="chevron_left" size={22} />
          </button>
          <h2
            id="upload-item-title"
            className="font-title text-title-md text-light-on-surface tabular-nums"
          >
            {index + 1} / {items.length}
          </h2>
          <div className="flex gap-gutter-xs">
            <button
              type="button"
              onClick={() => next && onOpen(next.id)}
              disabled={!next}
              aria-label="次へ"
              className={roundButton}
            >
              <Icon name="chevron_right" size={22} />
            </button>
            <button type="button" onClick={onClose} aria-label="閉じる" className={roundButton}>
              <Icon name="close" size={20} />
            </button>
          </div>
        </div>

        <div className="w-full h-[38dvh] rounded bg-light-inverse-surface overflow-hidden flex items-center justify-center">
          {url &&
            (item.type === 'video' ? (
              <video
                key={url}
                src={url}
                poster={item.previewUrl ?? undefined}
                controls
                playsInline
                className="w-full h-full object-contain"
              />
            ) : (
              <img src={url} alt={item.file.name} className="w-full h-full object-contain" />
            ))}
        </div>
        {item.takenAt && (
          <p className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
            {longDate(item.takenAt)}
          </p>
        )}
        {item.error && (
          <p role="alert" className="font-body text-body-sm text-light-error">
            {item.error}
          </p>
        )}

        <div className="flex flex-col gap-gutter-sm" role="group" aria-label="写っている家族">
          <span className="font-title text-title-sm text-light-on-surface">写っている家族</span>
          <div className="flex flex-wrap gap-gutter-sm">
            {members.map((member) => {
              const active = item.people.includes(member.id);
              return (
                <PersonChip
                  key={member.id}
                  member={member}
                  active={active}
                  onClick={() => queue.tag([item.id], member.id, !active)}
                />
              );
            })}
          </div>
        </div>

        <label className="flex flex-col gap-gutter-sm">
          <span className="font-title text-title-sm text-light-on-surface">
            {item.type === 'video' ? 'この動画だけのコメント' : 'この写真だけのコメント'}
          </span>
          <textarea
            rows={2}
            value={item.caption}
            onChange={(e) => queue.setItemCaption(item.id, e.target.value)}
            placeholder={sharedCaption.trim() || '空欄なら、全部に共通のコメントが入ります'}
            className="w-full rounded-md bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-gutter-sm font-body text-[16px] leading-6 text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary"
          />
        </label>

        <button
          type="button"
          onClick={remove}
          className="self-center inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-sm rounded-full text-light-error font-label text-label-lg hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          <Icon name="remove_circle" size={18} />
          <span>追加するのをやめる</span>
        </button>
      </div>
    </div>
  );
}
