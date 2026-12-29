import { useLayoutEffect, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { previewStatus } from '../components/PreviewNote';
import { PreviewVideo } from '../components/PreviewVideo';
import { usePicture } from '../utils/usePicture';
import { SharedPicture } from './SharedPicture';
import type { SharedMoment } from './sharedLink';

interface SharedViewerProps {
  moments: SharedMoment[];
  start: number;
  onClose: () => void;
}

const BUTTON =
  'inline-flex items-center justify-center w-11 h-11 rounded-full bg-light-inverse-on-surface/15 disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary';

/** The photos side by side over the whole screen, to swipe through. */
export function SharedViewer({ moments, start, onClose }: SharedViewerProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const stripRef = useRef<HTMLUListElement>(null);
  const [index, setIndex] = useState(start);

  const show = (next: number, behavior: ScrollBehavior) => {
    const strip = stripRef.current;
    strip?.scrollTo({ left: next * strip.clientWidth, behavior });
  };

  useLayoutEffect(() => {
    dialogRef.current?.showModal();
    show(start, 'instant');
  }, [start]);

  const handleScroll = () => {
    const strip = stripRef.current;
    if (!strip) return;
    const next = Math.round(strip.scrollLeft / strip.clientWidth);
    if (next === index) return;
    setIndex(next);
    strip.querySelectorAll('video').forEach((video) => video.pause());
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    // In a video the arrows wind.
    if (!step || e.target instanceof HTMLVideoElement) return;
    e.preventDefault();
    show(index + step, 'smooth');
  };

  return (
    <dialog
      ref={dialogRef}
      aria-label="写真を大きく見る"
      // Also fired by Escape.
      onClose={onClose}
      onKeyDown={handleKeyDown}
      className="fixed inset-0 w-full h-full max-w-none max-h-none bg-light-inverse-surface text-light-inverse-on-surface flex flex-col"
    >
      <div className="flex justify-end px-page-margin py-gutter-sm">
        <button
          type="button"
          onClick={() => dialogRef.current?.close()}
          aria-label="閉じる"
          className={BUTTON}
        >
          <Icon name="close" size={22} />
        </button>
      </div>

      <ul
        ref={stripRef}
        onScroll={handleScroll}
        className="flex-1 min-h-0 flex overflow-x-auto overscroll-x-contain snap-x snap-mandatory no-scrollbar"
      >
        {moments.map((moment, i) => (
          <li
            key={moment.media_url}
            className="relative w-full h-full shrink-0 snap-center snap-always flex items-center justify-center"
          >
            {moment.type === 'video' ? (
              <SharedVideo moment={moment} />
            ) : (
              <SharedPicture
                src={moment.media_url}
                alt={`${i + 1}枚目の写真`}
                className="max-w-full max-h-full object-contain"
                failedText="この写真は表示できません。"
              />
            )}
          </li>
        ))}
      </ul>

      {moments.length > 1 && (
        <div className="flex items-center justify-center gap-gutter-xl px-page-margin py-gutter-md">
          <button
            type="button"
            onClick={() => show(index - 1, 'smooth')}
            disabled={index === 0}
            aria-label="前へ"
            className={BUTTON}
          >
            <Icon name="chevron_left" size={22} />
          </button>
          <span className="font-mono text-mono-sm tabular-nums">
            {index + 1} / {moments.length}
          </span>
          <button
            type="button"
            onClick={() => show(index + 1, 'smooth')}
            disabled={index === moments.length - 1}
            aria-label="次へ"
            className={BUTTON}
          >
            <Icon name="chevron_right" size={22} />
          </button>
        </div>
      )}
    </dialog>
  );
}

function SharedVideo({ moment }: { moment: SharedMoment }) {
  const [failed, setFailed] = useState(false);
  const picture = usePicture(moment.image_url);
  if (failed) {
    return <p className="font-body text-body-md">この動画は再生できません。</p>;
  }
  return (
    <PreviewVideo
      src={moment.media_url}
      poster={moment.image_url}
      status={previewStatus(moment.image_url, picture)}
      preload="none"
      onError={() => setFailed(true)}
      className="w-full h-full object-contain"
    />
  );
}
