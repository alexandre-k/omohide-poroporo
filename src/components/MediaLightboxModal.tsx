import { useEffect, useState } from 'react';
import type { LightboxPayload, MomentItem } from '../types';
import { neighbour } from '../utils/momentPages';
import { useMomentPages } from '../utils/useMomentPages';
import { Icon } from './Icon';
import { LightboxReactions } from './LightboxReactions';
import { LightboxVideo } from './LightboxVideo';
import { MomentMenu } from './MomentMenu';
import { PlaceButton } from './PlaceButton';
import { PreviewNote } from './PreviewNote';
import { SafeImage } from './SafeImage';
import { isTopDialogOpen } from './TopDialog';

interface MediaLightboxModalProps {
  payload: LightboxPayload;
  onClose: () => void;
  onMomentChange: (moment: MomentItem) => void;
  onPreviewMade: (moment: MomentItem) => void;
  onShareMoment: (moment: MomentItem) => void;
  onSaveMoment: (moment: MomentItem) => void;
  onEditMoment: (moment: MomentItem) => void;
  onShowDetails: (moment: MomentItem) => void;
  onDeleteMoment: (moment: MomentItem) => void;
  onFrameMoment: (moment: MomentItem) => void;
}

/** How many posts before the first or the last loaded one the next part is fetched. */
const LOAD_AHEAD = 5;

const BUTTON =
  'inline-flex items-center justify-center h-11 rounded-full text-light-inverse-on-surface hover:bg-light-inverse-on-surface/25 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary';
const ROUND_BUTTON = `${BUTTON} w-11 bg-light-inverse-on-surface/15`;
const STEP_BUTTON = `${BUTTON} gap-gutter-xs px-gutter-lg font-label text-label-lg disabled:opacity-40`;

/** The small picture from the timeline fills the wait for the original, and stands in for one
 * that this browser cannot show. */
function Photo({ moment }: { moment: MomentItem }) {
  const [failed, setFailed] = useState(false);
  const [seen, setSeen] = useState(false);
  const layer = 'absolute inset-0 w-full h-full object-contain';
  return (
    <div className="relative w-full h-full lg:max-w-5xl">
      <SafeImage
        src={moment.imageUrl}
        alt={failed ? moment.title : ''}
        onLoad={() => setSeen(true)}
        className={layer}
      />
      {!failed && (
        <img
          src={moment.mediaUrl}
          alt={moment.title}
          referrerPolicy="no-referrer"
          onLoad={() => setSeen(true)}
          onError={() => setFailed(true)}
          className={layer}
        />
      )}
      {!seen && !failed && <PreviewNote about="photo" />}
    </div>
  );
}

export function MediaLightboxModal({
  payload,
  onClose,
  onMomentChange,
  onPreviewMade,
  onShareMoment,
  onSaveMoment,
  onEditMoment,
  onShowDetails,
  onDeleteMoment,
  onFrameMoment,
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
      <header className="relative z-10 flex items-center justify-between gap-gutter-md px-gutter-md py-gutter-sm">
        <button
          type="button"
          onClick={onClose}
          aria-label="全画面表示を閉じる"
          className={ROUND_BUTTON}
        >
          <Icon name="close" size={22} />
        </button>

        <div className="flex flex-col items-center text-center min-w-0">
          <span
            id="lightbox-title"
            className="font-title text-title-sm text-light-inverse-on-surface truncate max-w-full"
          >
            {payload.titleOverride ?? activeItem.authorName}
          </span>
          <span className="font-mono text-mono-sm text-light-inverse-on-surface/75 tabular-nums">
            {activeItem.dateKnown ? activeItem.fullDateLabel : '撮影日の記録なし'}
          </span>
        </div>

        <div className="flex items-center gap-gutter-xs shrink-0">
          <button
            type="button"
            onClick={() => onShareMoment(activeItem)}
            aria-label="この思い出を共有"
            className={ROUND_BUTTON}
          >
            <Icon name="ios_share" size={20} />
          </button>
          <MomentMenu
            key={activeItem.id}
            moment={activeItem}
            onSave={() => onSaveMoment(activeItem)}
            onShowDetails={() => onShowDetails(activeItem)}
            onEdit={() => onEditMoment(activeItem)}
            onDelete={() => onDeleteMoment(activeItem)}
            onFrame={() => onFrameMoment(activeItem)}
            buttonClassName={ROUND_BUTTON}
            iconSize={22}
          />
        </div>
      </header>

      {/* Center Media Stage */}
      <div className="relative flex-1 min-h-0 flex items-center justify-center lg:px-gutter-xl overflow-hidden">
        {activeItem.type === 'video' ? (
          <LightboxVideo key={activeItem.id} moment={activeItem} onPreviewMade={onPreviewMade} />
        ) : (
          <Photo key={activeItem.id} moment={activeItem} />
        )}
      </div>

      {/* Bottom Caption & Prev/Next Bar */}
      <footer className="px-page-margin pt-gutter-md pb-gutter-sm">
        <div className="max-w-3xl mx-auto flex flex-col gap-gutter-sm">
          {activeItem.place && (
            <PlaceButton
              place={activeItem.place}
              onClick={() => onShowDetails(activeItem)}
              className="self-start max-w-full -my-gutter-sm text-light-inverse-on-surface/85 hover:text-light-inverse-on-surface focus-visible:ring-light-inverse-primary"
            />
          )}

          {activeItem.caption && (
            // A long one scrolls, so that it never pushes the photo off the screen.
            <p
              key={`caption-${activeItem.id}`}
              className="max-h-18 overflow-y-auto overscroll-contain font-body text-body-md text-light-inverse-on-surface text-pretty"
            >
              {activeItem.caption}
            </p>
          )}

          <LightboxReactions
            key={activeItem.id}
            momentId={activeItem.id}
            startWithComments={payload.showComments}
          />

          <div className="-mx-gutter-sm flex items-center justify-between gap-gutter-md">
            <button
              type="button"
              onClick={() => previous && onMomentChange(previous)}
              disabled={!previous}
              className={STEP_BUTTON}
            >
              <Icon name="chevron_left" size={22} />
              <span>前へ</span>
            </button>

            <span className="font-mono text-mono-sm text-light-inverse-on-surface/75 tabular-nums">
              {index < 0 ? '1 / 1' : `${pages.newer + index + 1} / ${pages.total}`}
            </span>

            <button
              type="button"
              onClick={() => next && onMomentChange(next)}
              disabled={!next}
              className={STEP_BUTTON}
            >
              <span>次へ</span>
              <Icon name="chevron_right" size={22} />
            </button>
          </div>
        </div>
      </footer>
    </div>
  );
}
