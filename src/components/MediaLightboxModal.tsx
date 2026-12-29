import { useEffect, useState } from 'react';
import {
  formatDurationSeconds,
  parseDurationToSeconds,
} from '../data/keepsakeData';
import type { LightboxPayload, MomentItem } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface MediaLightboxModalProps {
  payload: LightboxPayload | null;
  onClose: () => void;
  onIndexChange: (nextIndex: number) => void;
  onShareMoment: (moment: MomentItem) => void;
}

export function MediaLightboxModal({
  payload,
  onClose,
  onIndexChange,
  onShareMoment,
}: MediaLightboxModalProps) {
  const [isPlaying, setIsPlaying] = useState(false);
  const [elapsed, setElapsed] = useState(0);

  const items = payload?.items ?? [];
  const currentIndex = payload?.index ?? 0;
  const activeItem = items[currentIndex] ?? null;
  const totalDurationSec = parseDurationToSeconds(activeItem?.duration);

  useEffect(() => {
    setIsPlaying(false);
    setElapsed(0);
  }, [currentIndex, activeItem?.id]);

  useEffect(() => {
    if (!isPlaying || !activeItem || activeItem.type !== 'video') return;
    const timer = window.setInterval(() => {
      setElapsed((prev) => {
        if (prev + 1 >= totalDurationSec) {
          setIsPlaying(false);
          return 0;
        }
        return prev + 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [isPlaying, activeItem, totalDurationSec]);

  useEffect(() => {
    if (!payload || items.length === 0) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      } else if (e.key === 'ArrowLeft') {
        onIndexChange((currentIndex - 1 + items.length) % items.length);
      } else if (e.key === 'ArrowRight') {
        onIndexChange((currentIndex + 1) % items.length);
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [payload, items.length, currentIndex, onClose, onIndexChange]);

  if (!payload || !activeItem) return null;

  const progressPct = Math.min(100, Math.round((elapsed / totalDurationSec) * 100));

  const handlePrev = () => {
    onIndexChange((currentIndex - 1 + items.length) % items.length);
  };

  const handleNext = () => {
    onIndexChange((currentIndex + 1) % items.length);
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="lightbox-title"
      className="fixed inset-0 z-50 bg-light-inverse-surface text-light-inverse-on-surface flex flex-col justify-between"
    >
      {/* Top Bar */}
      <header className="flex items-center justify-between gap-gutter-md px-page-margin py-gutter-md bg-light-inverse-surface/95 border-b border-light-inverse-on-surface/15">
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

        <button
          type="button"
          onClick={() => onShareMoment(activeItem)}
          aria-label="この思い出を共有"
          className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface hover:bg-light-inverse-on-surface/25 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
        >
          <Icon name="ios_share" size={20} />
        </button>
      </header>

      {/* Center Media Stage */}
      <div className="relative flex-1 flex items-center justify-center px-gutter-md py-gutter-md overflow-hidden">
        {activeItem.type === 'video' && activeItem.mediaUrl ? (
          <video
            key={activeItem.id}
            src={activeItem.mediaUrl}
            poster={activeItem.imageUrl}
            controls
            playsInline
            className="max-h-[66vh] max-w-full lg:max-w-4xl w-full object-contain rounded-md bg-black"
          />
        ) : (
          <SafeImage
            src={activeItem.mediaUrl ?? activeItem.imageUrl}
            alt={activeItem.title}
            className="max-h-[66vh] max-w-full lg:max-w-4xl w-full object-contain rounded-md"
          />
        )}

        {activeItem.type === 'video' && !activeItem.mediaUrl && (
          <div className="absolute inset-0 flex flex-col items-center justify-center pointer-events-none">
            <button
              type="button"
              onClick={() => setIsPlaying((prev) => !prev)}
              aria-label="動画を再生・一時停止"
              className={`pointer-events-auto inline-flex items-center justify-center w-16 h-16 rounded-full bg-light-primary text-light-on-primary shadow-xl hover:bg-light-primary-container transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary ${
                isPlaying ? 'opacity-75 hover:opacity-100' : 'opacity-100'
              }`}
            >
              <Icon name={isPlaying ? 'pause' : 'play_arrow'} size={34} filled />
            </button>

            <div className="pointer-events-auto absolute bottom-gutter-lg left-page-margin right-page-margin max-w-xl mx-auto bg-light-inverse-surface/90 border border-light-inverse-on-surface/20 rounded-full px-gutter-md py-gutter-xs flex items-center gap-gutter-sm">
              <span className="font-mono text-mono-sm text-light-inverse-on-surface tabular-nums w-10 text-left">
                {formatDurationSeconds(elapsed)}
              </span>
              <input
                type="range"
                min={0}
                max={totalDurationSec}
                value={elapsed}
                onChange={(e) => setElapsed(Number(e.target.value))}
                aria-label="再生位置"
                className="flex-1 h-1.5 accent-light-inverse-primary cursor-pointer"
              />
              <span className="font-mono text-mono-sm text-light-inverse-on-surface tabular-nums w-10 text-right">
                {activeItem.duration ?? formatDurationSeconds(totalDurationSec)}
              </span>
              <span className="sr-only">{progressPct}%</span>
            </div>
          </div>
        )}
      </div>

      {/* Bottom Caption & Prev/Next Bar */}
      <footer className="px-page-margin py-gutter-lg bg-light-inverse-surface/95 border-t border-light-inverse-on-surface/15">
        <div className="max-w-3xl mx-auto flex flex-col gap-gutter-md">
          <p className="font-body text-body-md text-light-inverse-on-surface text-pretty text-center sm:text-left">
            {activeItem.caption}
          </p>

          <div className="flex items-center justify-between gap-gutter-md">
            <button
              type="button"
              onClick={handlePrev}
              disabled={items.length <= 1}
              className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface font-label text-label-md hover:bg-light-inverse-on-surface/25 disabled:opacity-40 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-inverse-primary"
            >
              <Icon name="chevron_left" size={18} />
              <span>前へ</span>
            </button>

            <span className="font-mono text-mono-sm text-light-inverse-on-surface/75 tabular-nums">
              {currentIndex + 1} / {items.length}
            </span>

            <button
              type="button"
              onClick={handleNext}
              disabled={items.length <= 1}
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
