import { useEffect, useState } from 'react';
import { api, type OnThisDay } from '../api/client';
import type { MomentItem } from '../types';
import { Icon } from './Icon';
import { NO_PREVIEW } from './PreviewNote';
import { SafeImage } from './SafeImage';

interface OnThisDaySectionProps {
  onOpenLightbox: (items: MomentItem[], index: number) => void;
}

/** Photos from the same date in past years. Shows nothing on days without any. */
export function OnThisDaySection({ onOpenLightbox }: OnThisDaySectionProps) {
  const [memories, setMemories] = useState<OnThisDay | null>(null);

  useEffect(() => {
    let current = true;
    // The LINE message links to its own day, which may be over by the time it is opened.
    const day = new URLSearchParams(window.location.search).get('memories') ?? undefined;
    api
      .getOnThisDay(day)
      .then((loaded) => {
        if (current) setMemories(loaded);
      })
      // The timeline below works without it.
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);

  if (!memories || memories.items.length === 0) return null;
  const moments = memories.items.map((item) => item.moment);

  return (
    <section
      aria-labelledby="on-this-day-heading"
      className="mb-gutter-xl py-gutter-lg flex flex-col gap-gutter-md bg-light-surface-container rounded-lg animate-surface-enter"
    >
      <div className="px-gutter-lg flex items-center gap-gutter-sm">
        <Icon name="history" size={20} className="text-light-primary" />
        <h2
          id="on-this-day-heading"
          className="font-headline text-headline-sm text-light-on-surface"
        >
          {memories.title}
        </h2>
      </div>

      <ul className="flex gap-gutter-md px-gutter-lg overflow-x-auto no-scrollbar">
        {memories.items.map(({ moment, yearsAgoLabel }, index) => (
          <li key={moment.id} className="shrink-0">
            <button
              type="button"
              onClick={() => onOpenLightbox(moments, index)}
              aria-label={`${yearsAgoLabel}の${moment.type === 'video' ? '動画' : '写真'}を全画面で開く`}
              className="flex flex-col items-center gap-gutter-xs rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
            >
              <span className="relative block w-28 h-28 rounded overflow-hidden bg-light-surface-container">
                <SafeImage
                  src={moment.imageUrl}
                  alt={moment.title}
                  fallbackIcon={moment.type === 'video' ? 'movie' : 'photo'}
                  missingText={NO_PREVIEW}
                  className="w-full h-full object-cover"
                />
                {moment.type === 'video' && (
                  <span className="absolute bottom-gutter-xs right-gutter-xs inline-flex p-gutter-xs rounded-full bg-light-inverse-surface text-light-inverse-on-surface">
                    <Icon name="play_arrow" size={16} filled />
                  </span>
                )}
              </span>
              <span className="font-label text-label-md text-light-on-surface whitespace-nowrap">
                {yearsAgoLabel}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
