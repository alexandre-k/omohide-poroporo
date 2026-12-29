import { useEffect, useState } from 'react';
import type { ShareSheetPayload } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';
import { TopDialog } from './TopDialog';

interface ShareSheetModalProps {
  payload: ShareSheetPayload | null;
  onClose: () => void;
}

export function ShareSheetModal({ payload, onClose }: ShareSheetModalProps) {
  const [copied, setCopied] = useState<boolean | 'failed'>(false);

  useEffect(() => setCopied(false), [payload]);

  if (!payload) return null;
  const { link } = payload;

  const handleCopy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
    } catch {
      // Some in-app browsers refuse. The link itself can still be selected.
      setCopied('failed');
    }
  };

  const handleSend = (url: string) => {
    // Rejects when the person closes the phone's share menu.
    navigator.share({ text: payload.message, url }).catch(() => undefined);
  };

  return (
    <TopDialog labelledBy="share-sheet-title" onClose={onClose}>
      <div className="w-full max-w-md bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-lg animate-sheet-up">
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
            className="inline-flex items-center justify-center w-11 h-11 rounded-full bg-light-surface-container-low text-light-on-surface-variant hover:text-light-on-surface hover:bg-light-surface-container transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <Icon name="close" size={22} />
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
                  fallbackIcon={thumb.type === 'video' ? 'movie' : 'photo'}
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

        {link && (
          <div className="bg-light-surface-container-low border border-light-outline-variant rounded-md p-gutter-md flex items-center justify-between gap-gutter-sm">
            <div className="min-w-0 flex-1">
              <span className="font-label text-label-sm text-light-on-surface-variant block">
                共有リンク
              </span>
              <p
                className={`font-mono text-mono-sm text-light-on-surface select-all ${
                  copied === 'failed' ? 'break-all' : 'truncate'
                }`}
              >
                {link}
              </p>
              {copied === 'failed' && (
                <p role="status" className="mt-gutter-xs font-body text-body-sm text-light-error">
                  コピーできませんでした。リンクを長押ししてコピーしてください。
                </p>
              )}
            </div>
            <button
              type="button"
              onClick={() => void handleCopy(link)}
              className="shrink-0 inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full bg-light-surface-container-lowest border border-light-outline-variant text-light-primary font-label text-label-md hover:border-light-primary transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
            >
              <Icon name={copied === true ? 'check' : 'content_copy'} size={18} />
              <span>{copied === true ? 'コピーしました' : 'コピー'}</span>
            </button>
          </div>
        )}

        {link && 'share' in navigator && (
          <button
            type="button"
            onClick={() => handleSend(link)}
            className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            <Icon name="send" size={20} />
            <span>リンクを送る</span>
          </button>
        )}
      </div>
    </TopDialog>
  );
}
