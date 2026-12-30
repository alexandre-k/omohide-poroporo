import { useEffect, useState } from 'react';
import { api, type Space } from '../api/client';
import { bytesLabel } from '../utils/bytes';

/** For owners, who pay for more of it. Nothing is shown until there are numbers. */
export function SpaceSection() {
  const [space, setSpace] = useState<Space | null>(null);

  useEffect(() => {
    void api.getSpace().then(setSpace).catch(() => undefined);
  }, []);

  return space?.available ? <SpaceLine space={space} /> : null;
}

/** Of what is used, the trash is worth a word when emptying it would make a difference. */
function trashMatters({ limit, trash, low }: Available): boolean {
  if (limit === null) return false;
  return trash >= limit / 20 || (low && trash >= 500 * 1024 ** 2);
}

type Available = Extract<Space, { available: true }>;

export function SpaceLine({ space }: { space: Available }) {
  const { limit, used, trash, album, low } = space;
  // Google counts a new video a little later than the album does.
  const ofAlbum = Math.min(album, used);
  const percent = (bytes: number) => `${limit ? Math.min(100, (bytes / limit) * 100) : 0}%`;
  const free = limit === null ? null : Math.max(0, limit - used);

  return (
    <section className="flex flex-col gap-gutter-sm" aria-labelledby="space-heading">
      <div className="flex flex-wrap items-baseline justify-between gap-x-gutter-md">
        <h2 id="space-heading" className="font-title text-title-sm text-light-on-surface">
          Googleドライブの容量
        </h2>
        <p className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
          {limit === null
            ? `${bytesLabel(used)}を使用中`
            : `${bytesLabel(limit)}のうち${bytesLabel(used)}を使用中`}
        </p>
      </div>

      {limit !== null && (
        <div
          aria-hidden="true"
          className="relative h-1.5 rounded-full overflow-hidden bg-light-surface-container-highest"
        >
          <div
            className={`absolute inset-y-0 left-0 ${low ? 'bg-light-error/45' : 'bg-light-outline-variant'}`}
            style={{ width: percent(used) }}
          />
          <div
            className={`absolute inset-y-0 left-0 ${low ? 'bg-light-error' : 'bg-light-tertiary'}`}
            style={{ width: percent(ofAlbum) }}
          />
        </div>
      )}

      {low && free !== null && (
        <p className="font-body text-body-sm text-light-error text-pretty tabular-nums">
          {free > 0
            ? `残り${bytesLabel(free)}です。いっぱいになると、新しい写真や動画を保存できません。`
            : '空きがないため、新しい写真や動画を保存できません。'}
        </p>
      )}
      <p className="font-body text-body-sm text-light-on-surface-variant text-pretty tabular-nums">
        アルバムの写真・動画は{bytesLabel(ofAlbum)}です。GmailやGoogleフォトなども、同じ容量を使います。
      </p>
      {trashMatters(space) && (
        <p className="font-body text-body-sm text-light-on-surface-variant text-pretty tabular-nums">
          Googleドライブのゴミ箱に{bytesLabel(trash)}あります。空にするとその分が空きますが、消した写真や動画は元に戻せなくなります。
        </p>
      )}
    </section>
  );
}
