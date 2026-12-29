import type { MomentItem, Place } from '../types';
import { longDate } from '../utils/dates';
import { mapAround } from '../utils/maps';
import { Dialog } from './Dialog';
import { Icon } from './Icon';

const percent = (share: number) => `${share * 100}%`;

/** A map that comes with the album, so that no map service learns where the family has been. */
function PlaceMap({ place }: { place: Place }) {
  const view = mapAround(place, 3 / 2);
  return (
    <div className="relative w-full aspect-[3/2] overflow-hidden rounded-md bg-light-surface-container-low">
      <img
        src={view.url}
        alt=""
        className="absolute max-w-none"
        style={{ width: percent(view.zoom), left: percent(view.left), top: percent(view.top) }}
      />
      <span
        className="absolute -translate-x-1/2 -translate-y-[92%] text-light-primary leading-none"
        style={{ left: percent(view.pinLeft), top: percent(view.pinTop) }}
      >
        <Icon name="location_on" size={40} filled />
      </span>
    </div>
  );
}

interface MomentDetailsModalProps {
  moment: MomentItem;
  onClose: () => void;
}

/** When, where and with what a photo was taken, and who added it. */
export function MomentDetailsModal({ moment, onClose }: MomentDetailsModalProps) {
  const { place, camera } = moment;
  const rows = [
    {
      label: '撮影日時',
      value: moment.dateKnown ? longDate(moment.capturedAt) : '記録がありません',
    },
    { label: '撮影場所', value: place?.name ?? '記録がありません' },
    ...(camera ? [{ label: '撮影した機種', value: camera }] : []),
    { label: '追加した人', value: moment.authorName },
    { label: '追加した日時', value: longDate(moment.createdAt) },
  ];

  return (
    <Dialog titleId="moment-details-title" onClose={onClose}>
      <h2 id="moment-details-title" className="font-headline text-headline-sm">
        撮影情報
      </h2>
      {place && <PlaceMap place={place} />}
      <dl className="flex flex-col gap-gutter-md">
        {rows.map(({ label, value }) => (
          <div key={label}>
            <dt className="font-label text-label-md text-light-on-surface-variant">{label}</dt>
            <dd className="font-body text-body-lg text-light-on-surface">{value}</dd>
          </div>
        ))}
      </dl>
      {place && (
        <p className="font-body text-body-sm text-light-on-surface-variant">
          地名と地図は「国土数値情報（行政区域データ）」（国土交通省）とNatural Earthを加工して作成
        </p>
      )}
      <button
        type="button"
        onClick={onClose}
        className="h-12 rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
      >
        閉じる
      </button>
    </Dialog>
  );
}
