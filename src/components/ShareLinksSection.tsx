import { useEffect, useState } from 'react';
import { api, type ShareLink } from '../api/client';
import { shareLinkDeletion, shareLinkLabel } from '../deletion';
import type { DeleteRequest } from '../types';
import { Icon } from './Icon';

/** The links that still open something, so that one given to the wrong person can be stopped. */
export function ShareLinksSection({
  onRequestDelete,
}: {
  onRequestDelete: (request: DeleteRequest) => void;
}) {
  const [links, setLinks] = useState<ShareLink[] | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    api
      .getShares()
      .then(setLinks)
      .catch(() => setFailed(true));
  }, []);

  const handleDelete = (link: ShareLink) => {
    onRequestDelete(
      shareLinkDeletion(link, () =>
        setLinks((prev) => prev?.filter((l) => l.token !== link.token) ?? null),
      ),
    );
  };

  return (
    <section className="flex flex-col gap-gutter-md" aria-labelledby="share-links-heading">
      <div className="flex flex-col gap-gutter-xs">
        <h2
          id="share-links-heading"
          className="font-headline text-headline-md text-light-on-surface"
        >
          共有リンク
        </h2>
        <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
          期限が来ると、リンクは自動で消えます。その前に削除すると、すぐに見られなくなります。写真・動画は消えません。
        </p>
      </div>

      <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md divide-y divide-light-outline-variant shadow-sm">
        {!links?.length && (
          <p className="px-gutter-lg py-gutter-md font-body text-body-md text-light-on-surface-variant">
            {failed
              ? '共有リンクを読み込めませんでした。'
              : links
                ? '使えるリンクはありません。'
                : '読み込み中...'}
          </p>
        )}
        {links?.map((link) => (
          <div
            key={link.token}
            className="px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md"
          >
            <div className="flex flex-col min-w-0">
              <span className="font-title text-title-sm text-light-on-surface truncate">
                {shareLinkLabel(link)}
              </span>
              <span className="font-body text-body-sm text-light-on-surface-variant truncate">
                {link.endLabel}まで · {link.createdByName}
              </span>
            </div>
            <button
              type="button"
              onClick={() => handleDelete(link)}
              aria-label={`${shareLinkLabel(link)}の共有リンクを削除`}
              className="shrink-0 inline-flex items-center justify-center w-11 h-11 rounded-full text-light-on-surface-variant hover:text-light-error hover:bg-light-error-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-error"
            >
              <Icon name="delete" size={20} />
            </button>
          </div>
        ))}
      </div>
    </section>
  );
}
