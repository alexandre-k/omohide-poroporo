import { useEffect, useState } from 'react';
import type { ShareSheetPayload } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface ShareSheetModalProps {
  payload: ShareSheetPayload | null;
  onClose: () => void;
}

export function ShareSheetModal({ payload, onClose }: ShareSheetModalProps) {
  const [copied, setCopied] = useState(false);
  const [confirmed, setConfirmed] = useState(false);

  useEffect(() => {
    setCopied(false);
    setConfirmed(false);
  }, [payload]);

  useEffect(() => {
    if (!payload) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [payload, onClose]);

  if (!payload) return null;

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(payload.link);
    } catch {
      // Clipboard API may be blocked in restricted iframes; still confirm visually
    }
    setCopied(true);
  };

  const handleConfirmShare = async () => {
    if (navigator.share) {
      try {
        await navigator.share({
          title: payload.title,
          text: payload.subtitle,
          url: payload.link,
        });
      } catch {
        // User cancelled or iframe blocked native share sheet
      }
    }
    setConfirmed(true);
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="share-sheet-title"
      className="fixed inset-0 z-50 bg-light-on-surface/40 backdrop-blur-[2px] flex items-end sm:items-center justify-center p-gutter-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-md bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-lg animate-sheet-up"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-gutter-sm">
          <div className="flex flex-col gap-gutter-xs min-w-0">
            <h2
              id="share-sheet-title"
              className="font-headline text-headline-sm text-light-on-surface"
            >
              {payload.title}
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
              {payload.subtitle}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="共有シートを閉じる"
            className="inline-flex items-center justify-center w-9 h-9 rounded-full bg-light-surface-container-low text-light-on-surface-variant hover:text-light-on-surface hover:bg-light-surface-container transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <Icon name="close" size={18} />
          </button>
        </div>

        {payload.thumbnails.length > 0 && (
          <div className="flex items-center gap-gutter-sm overflow-x-auto no-scrollbar py-gutter-xs">
            {payload.thumbnails.map((thumb, idx) => (
              <div
                key={`${thumb.url}-${idx}`}
                className="relative w-16 h-16 rounded overflow-hidden border border-light-outline-variant shrink-0 bg-light-surface-container"
              >
                <SafeImage
                  src={thumb.url}
                  alt={thumb.alt}
                  className="w-full h-full object-cover"
                />
                {thumb.type === 'video' && (
                  <span className="absolute bottom-1 right-1 w-4 h-4 rounded-full bg-light-inverse-surface text-light-inverse-on-surface flex items-center justify-center">
                    <Icon name="play_arrow" size={12} filled />
                  </span>
                )}
              </div>
            ))}
          </div>
        )}

        <div className="bg-light-surface-container-low border border-light-outline-variant rounded-md p-gutter-md flex items-center justify-between gap-gutter-sm">
          <div className="min-w-0 flex-1">
            <span className="font-label text-label-sm text-light-on-surface-variant block">
              共有リンク
            </span>
            <p className="font-mono text-mono-sm text-light-on-surface truncate">
              {payload.link}
            </p>
          </div>
          <button
            type="button"
            onClick={handleCopy}
            className="shrink-0 inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-lowest border border-light-outline-variant text-light-primary font-label text-label-md hover:border-light-primary transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <Icon name={copied ? 'check' : 'content_copy'} size={16} />
            <span>{copied ? 'コピーしました' : 'コピー'}</span>
          </button>
        </div>

        <button
          type="button"
          onClick={handleConfirmShare}
          className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
        >
          <Icon name="send" size={20} />
          <span>{payload.confirmLabel}</span>
        </button>

        {confirmed && (
          <p
            role="status"
            className="font-body text-body-sm text-light-tertiary text-center"
          >
            {payload.confirmDoneText}
          </p>
        )}
      </div>
    </div>
  );
}
