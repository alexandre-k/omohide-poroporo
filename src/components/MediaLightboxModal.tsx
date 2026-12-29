import { useEffect } from 'react';
import type { LightboxPayload, MomentItem } from '../types';
import { neighbour } from '../utils/momentPages';
import { useMomentPages } from '../utils/useMomentPages';
import { Icon } from './Icon';
import { LightboxReactions } from './LightboxReactions';
import { MomentMenu } from './MomentMenu';
import { SafeImage } from './SafeImage';
import { isTopDialogOpen } from './TopDialog';

interface MediaLightboxModalProps {
  payload: LightboxPayload;
  onClose: () => void;
  onMomentChange: (moment: MomentItem) => void;
  onShareMoment: (moment: MomentItem) => void;
  onSaveMoment: (moment: MomentItem) => void;
  onEditMoment: (moment: MomentItem) => void;
  onDeleteMoment: (moment: MomentItem) => void;
}

/** How many posts before the first or the last loaded one the next part is fetched. */
const LOAD_AHEAD = 5;

export function MediaLightboxModal({
  payload,
  onClose,
  onMomentChange,
  onShareMoment,
  onSaveMoment,
  onEditMoment,
  onDeleteMoment,
}: MediaLightboxModalProps) {
  const { moment: activeItem, pager } = payload;
  const pages = useMomentPages(pager);
  const index = pages.moments.findIndex((m) => m.id === activeItem.id);
  const previous = neighbour(pages, activeItem.id, -1);
  const next = neighbour(pages, activeItem.id, 1);

  const nearEnd = index >= 0 && index >= pages.moments.length - LOAD_AHEAD;
  useEffect(() => {
    if (nearEnd) pager.loadMore();
  }, [pager, nearEnd, index, pages.moments.length]);

  const nearStart = index >= 0 && index < LOAD_AHEAD;
  useEffect(() => {
    if (nearStart) pager.loadNewer();
  }, [pager, nearStart, index, pages.moments.length]);

  useEffect(() => {
    const handleKey = (e: KeyboardEvent) => {
      if (isTopDialogOpen()) return;
      if (e.key === 'Escape') {
        onClose();
      } else if (e.key === 'ArrowLeft') {
        if (previous) onMomentChange(previous);
      } else if (e.key === 'ArrowRight') {
        if (next) onMomentChange(next);
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [previous, next, onClose, onMomentChange]);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="lightbox-title"
      className="fixed inset-0 z-50 bg-light-inverse-surface text-light-inverse-on-surface flex flex-col justify-between"
    >
      {/* Top Bar */}
      <header className="relative z-10 flex items-center justify-between gap-gutter-md px-page-margin py-gutter-md bg-light-inverse-surface/95 border-b border-light-inverse-on-surface/15">
        <button
          type="button"
          onClick={onClose}
          aria-label="全画面表示を閉じる"
          className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface hover:bg-light-inverse-on-surface/25 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
        >
          <Icon name="close" size={22} />
        </button>

        <div className="flex flex-col items-center text-center min-w-0">
          <span
            id="lightbox-title"
            className="font-title text-title-sm text-light-inverse-on-surface truncate max-w-[200px] sm:max-w-sm"
          >
            {payload.titleOverride ?? activeItem.authorName}
          </span>
          <span className="font-mono text-mono-sm text-light-inverse-on-surface/75 tabular-nums">
            {activeItem.fullDateLabel}
          </span>
        </div>

        <div className="flex items-center gap-gutter-xs shrink-0">
          <button
            type="button"
            onClick={() => onShareMoment(activeItem)}
            aria-label="この思い出を共有"
            className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface hover:bg-light-inverse-on-surface/25 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
          >
            <Icon name="ios_share" size={20} />
          </button>
          <MomentMenu
            key={activeItem.id}
            moment={activeItem}
            onSave={() => onSaveMoment(activeItem)}
            onEdit={() => onEditMoment(activeItem)}
            onDelete={() => onDeleteMoment(activeItem)}
            buttonClassName="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface hover:bg-light-inverse-on-surface/25 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
            iconSize={22}
          />
        </div>
      </header>

      {/* Center Media Stage */}
      <div className="relative flex-1 min-h-0 flex items-center justify-center px-gutter-md py-gutter-md overflow-hidden">
        {activeItem.type === 'video' ? (
          <video
            key={activeItem.id}
            src={activeItem.mediaUrl}
            poster={activeItem.imageUrl}
            controls
            playsInline
            className="max-h-full max-w-full lg:max-w-4xl w-full object-contain rounded-md bg-black"
          />
        ) : (
          <SafeImage
            src={activeItem.mediaUrl}
            alt={activeItem.title}
            className="max-h-full max-w-full lg:max-w-4xl w-full object-contain rounded-md"
          />
        )}
      </div>

      {/* Bottom Caption & Prev/Next Bar */}
      <footer className="px-page-margin py-gutter-lg bg-light-inverse-surface/95 border-t border-light-inverse-on-surface/15">
        <div className="max-w-3xl mx-auto flex flex-col gap-gutter-md">
          <p className="font-body text-body-md text-light-inverse-on-surface text-pretty text-center sm:text-left">
            {activeItem.caption}
          </p>

          <LightboxReactions
            key={activeItem.id}
            momentId={activeItem.id}
            startWithComments={payload.showComments}
          />

          <div className="flex items-center justify-between gap-gutter-md">
            <button
              type="button"
              onClick={() => previous && onMomentChange(previous)}
              disabled={!previous}
              className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface font-label text-label-md hover:bg-light-inverse-on-surface/25 disabled:opacity-40 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
            >
              <Icon name="chevron_left" size={18} />
              <span>前へ</span>
            </button>

            <span className="font-mono text-mono-sm text-light-inverse-on-surface/75 tabular-nums">
              {index < 0 ? '1 / 1' : `${pages.newer + index + 1} / ${pages.total}`}
            </span>

            <button
              type="button"
              onClick={() => next && onMomentChange(next)}
              disabled={!next}
              className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface font-label text-label-md hover:bg-light-inverse-on-surface/25 disabled:opacity-40 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
            >
              <span>次へ</span>
              <Icon name="chevron_right" size={18} />
            </button>
          </div>
        </div>
      </footer>
    </div>
  );
}
