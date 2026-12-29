import { useEffect, useRef } from 'react';
import type { MomentPagesState } from '../utils/momentPages';

interface LoadMoreProps {
  pages: MomentPagesState;
  onLoadMore: () => void;
}

/** The end of a list that loads as it is scrolled. The button is there for when that fails. */
export function LoadMore({ pages, onLoadMore }: LoadMoreProps) {
  const { moments, hasMore, status } = pages;
  const ref = useRef<HTMLDivElement | null>(null);
  const loadsByItself = hasMore && status === 'ready';

  // Watched anew after every part: a short one can leave the end in view, which is no change
  // that the observer would report.
  useEffect(() => {
    if (!loadsByItself || !ref.current) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) onLoadMore();
      },
      { rootMargin: '1200px 0px' },
    );
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [loadsByItself, moments.length, onLoadMore]);

  if (!hasMore) {
    return moments.length > 0 ? (
      <p className="py-gutter-md text-center font-body text-body-sm text-light-on-surface-variant">
        これですべてです
      </p>
    ) : null;
  }

  return (
    <div
      ref={ref}
      role="status"
      className="py-gutter-md flex flex-col items-center gap-gutter-sm text-center font-body text-body-sm text-light-on-surface-variant"
    >
      {status === 'loading' && <p>読み込み中...</p>}
      {status === 'failed' && <p>読み込めませんでした。通信状況を確認してください。</p>}
      {status !== 'loading' && (
        <button
          type="button"
          onClick={onLoadMore}
          className="px-gutter-lg py-gutter-xs rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant font-label text-label-md hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          {status === 'failed' ? 'もう一度読み込む' : 'もっと見る'}
        </button>
      )}
    </div>
  );
}
