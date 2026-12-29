import { memo } from 'react';
import type { FamilyMember } from '../types';
import { durationLabel, shortDate } from '../upload/labels';
import { similarPost, type UploadItem } from '../upload/queue';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface UploadTileProps {
  item: UploadItem;
  position: number;
  people: FamilyMember[];
  /** The person being tagged right now: a tap adds or removes them. */
  tagging: FamilyMember | null;
  large: boolean;
  onTap: (item: UploadItem) => void;
}

/** One picked file: a small picture, who is in it, when it was taken, and how far it got. */
export const UploadTile = memo(function UploadTile({
  item,
  position,
  people,
  tagging,
  large,
  onTap,
}: UploadTileProps) {
  const isVideo = item.type === 'video';
  const chosen = tagging !== null && people.some((p) => p.id === tagging.id);
  const names = people.map((p) => p.shortName).join('・');
  const what = `${position}件目の${isVideo ? '動画' : '写真'}`;

  return (
    <button
      type="button"
      onClick={() => onTap(item)}
      aria-pressed={tagging ? chosen : undefined}
      aria-label={
        tagging
          ? `${what}に${tagging.shortName}が写っている`
          : `${what}を開く。写っている人：${names || '未選択'}`
      }
      className={`relative w-full overflow-hidden rounded bg-light-surface-container select-none touch-manipulation transition-shadow focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
        large ? 'aspect-[4/3]' : 'aspect-square'
      } ${chosen ? 'ring-4 ring-inset ring-light-primary' : ''}`}
    >
      {item.previewUrl ? (
        <SafeImage
          src={item.previewUrl}
          alt=""
          className={`w-full h-full object-cover ${tagging && !chosen ? 'opacity-80' : ''}`}
        />
      ) : (
        <span
          className={`w-full h-full flex flex-col items-center justify-center gap-gutter-xs px-gutter-xs text-light-on-surface-variant ${
            item.previewUrl === undefined ? 'animate-pulse' : ''
          }`}
        >
          <Icon name={isVideo ? 'movie' : 'photo'} size={28} className="text-light-primary/60" />
          {item.previewUrl === undefined && (
            <span className="font-body text-[11px] leading-tight text-center">
              プレビュー
              <br />
              作成中
            </span>
          )}
          {item.previewUrl === null && (
            <span className="font-body text-body-sm truncate max-w-full">{item.file.name}</span>
          )}
        </span>
      )}

      {chosen && (
        <span className="absolute inset-0 ring-4 ring-inset ring-light-primary rounded" />
      )}

      {/* While tagging, the check mark needs that place. */}
      {item.takenAt && !tagging && (
        <span className="absolute top-1 left-1 px-1.5 py-0.5 rounded-full bg-light-inverse-surface/85 text-light-inverse-on-surface font-mono text-[11px] leading-tight tabular-nums">
          {shortDate(item.takenAt)}
        </span>
      )}

      {tagging && (
        <span
          className={`absolute top-1 right-1 w-6 h-6 rounded-full flex items-center justify-center ${
            chosen
              ? 'bg-light-primary text-light-on-primary'
              : 'bg-light-surface-container-lowest/80 border border-light-outline'
          }`}
        >
          {chosen && <Icon name="check" size={16} />}
        </span>
      )}
      {!tagging && item.status !== 'failed' && similarPost(item) && (
        <span className="absolute top-7 left-1 px-1.5 py-0.5 rounded-full bg-light-primary text-light-on-primary font-label text-label-sm">
          もうある？
        </span>
      )}
      {item.status === 'failed' && !tagging && (
        <span className="absolute top-1 right-1 w-6 h-6 rounded-full bg-light-error text-light-on-error flex items-center justify-center">
          <Icon name="error" size={16} />
        </span>
      )}

      <span className="absolute bottom-1.5 left-1 right-1 flex items-end justify-between gap-1">
        {people.length > 0 ? (
          <span className="flex -space-x-1.5">
            {people.slice(0, 4).map((person) => (
              <SafeImage
                key={person.id}
                src={person.avatar}
                alt=""
                fallbackLabel={person.shortName.slice(0, 1)}
                className="w-6 h-6 rounded-full object-cover border border-light-surface-container-lowest overflow-hidden"
              />
            ))}
            {people.length > 4 && (
              <span className="w-6 h-6 rounded-full bg-light-inverse-surface text-light-inverse-on-surface text-[11px] flex items-center justify-center">
                +{people.length - 4}
              </span>
            )}
          </span>
        ) : (
          <span className="px-1.5 py-0.5 rounded-full border border-dashed border-light-primary bg-light-surface-container-lowest/90 text-light-primary font-label text-label-sm">
            だれ？
          </span>
        )}
        {isVideo && (
          <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-full bg-light-inverse-surface/85 text-light-inverse-on-surface font-mono text-[11px] leading-tight tabular-nums">
            <Icon name="play_arrow" size={12} filled />
            {item.durationSec !== undefined && durationLabel(item.durationSec)}
          </span>
        )}
      </span>

      {item.status === 'sending' && (
        <span className="absolute bottom-0 inset-x-0 h-1 bg-light-inverse-surface/40">
          <span
            className="block h-full bg-light-primary transition-all duration-200"
            style={{ width: `${(item.sentBytes / Math.max(1, item.file.size)) * 100}%` }}
          />
        </span>
      )}
    </button>
  );
});
