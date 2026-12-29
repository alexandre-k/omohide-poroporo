import { useEffect, useState } from 'react';
import { useFamily } from '../family';
import { longDate } from '../upload/labels';
import { similarPost, type UploadItem, type UploadQueue } from '../upload/queue';
import { Icon } from './Icon';
import { PersonChip } from './PersonChip';
import { PreviewNote } from './PreviewNote';
import { PreviewVideo } from './PreviewVideo';
import { SafeImage } from './SafeImage';
import { TopDialog } from './TopDialog';

interface UploadItemSheetProps {
  queue: UploadQueue;
  items: UploadItem[];
  item: UploadItem;
  sharedCaption: string;
  onOpen: (id: string) => void;
  onClose: () => void;
}

const roundButton =
  'inline-flex items-center justify-center w-11 h-11 rounded-full bg-light-surface-container-low text-light-on-surface-variant hover:bg-light-surface-container disabled:opacity-30 transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';

function PickedPhoto({ url, name }: { url: string; name: string }) {
  const [state, setState] = useState<'loading' | 'seen' | 'broken'>('loading');
  return (
    <>
      {state !== 'broken' && (
        <img
          src={url}
          alt={name}
          onLoad={() => setState('seen')}
          onError={() => setState('broken')}
          className="w-full h-full object-contain"
        />
      )}
      {state !== 'seen' && <PreviewNote about={state === 'broken' ? 'brokenPhoto' : 'photo'} />}
    </>
  );
}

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
  const similar = similarPost(item);
  const kind = item.type === 'video' ? '動画' : '写真';

  // Only the open file is loaded in full. Phones cannot hold a hundred of them.
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    const created = URL.createObjectURL(item.file);
    setUrl(created);
    return () => URL.revokeObjectURL(created);
  }, [item.file]);

  const remove = () => {
    const neighbour = next ?? previous;
    queue.remove(item.id);
    if (neighbour) onOpen(neighbour.id);
    else onClose();
  };

  return (
    <TopDialog labelledBy="upload-item-title" onClose={onClose}>
      <div className="w-full max-w-md max-h-full overflow-y-auto overscroll-contain bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-md animate-sheet-up">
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

        <div className="relative w-full h-[38dvh] rounded bg-light-inverse-surface overflow-hidden flex items-center justify-center">
          {url &&
            (item.type === 'video' ? (
              <PreviewVideo
                key={url}
                src={url}
                poster={item.previewUrl}
                status={
                  item.previewUrl ? 'ready' : item.previewUrl === undefined ? 'making' : 'none'
                }
                className="w-full h-full object-contain"
              />
            ) : (
              <PickedPhoto key={url} url={url} name={item.file.name} />
            ))}
        </div>
        {item.takenAt && (
          <p className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
            {longDate(item.takenAt)}
          </p>
        )}
        {similar && (
          <div className="flex items-center gap-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant p-gutter-sm">
            <SafeImage
              src={similar.imageUrl}
              alt={`アルバムにある${kind}`}
              className="w-16 h-16 rounded object-cover shrink-0"
            />
            <p className="font-body text-body-sm text-light-on-surface text-pretty">
              同じ日時の{kind}が、もうアルバムにあります。同じものなら、下の「追加するのをやめる」を押してください。
            </p>
          </div>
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
            この{kind}だけのコメント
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
          className="self-center inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full text-light-error font-label text-label-lg hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          <Icon name="remove_circle" size={18} />
          <span>追加するのをやめる</span>
        </button>
      </div>
    </TopDialog>
  );
}
