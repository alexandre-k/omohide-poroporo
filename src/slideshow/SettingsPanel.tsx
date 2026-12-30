import type { ReactNode } from 'react';
import { Icon } from '../components/Icon';
import { SafeImage } from '../components/SafeImage';
import { useFamily } from '../family';
import { select, yearsIn, type Selection, type SlideshowItem } from './items';
import { ORDERS, PHOTO_SECONDS, STYLES, type FrameSettings } from './settings';

interface SettingsPanelProps {
  items: SlideshowItem[];
  /** Who and when, as it is shown now. */
  selection: Selection;
  /** How many that is. */
  count: number;
  settings: FrameSettings;
  onChange: (change: Partial<FrameSettings>) => void;
}

/** Under the frame, or beside it on a wide screen: whom it shows, and how it looks. */
export function SettingsPanel({
  items,
  selection,
  count,
  settings,
  onChange,
}: SettingsPanelProps) {
  const { members } = useFamily();
  const people = members.filter((m) => items.some((item) => item.people.includes(m.id)));
  const years = yearsIn(select(items, { person: selection.person, year: null }));

  return (
    <div className="ss-settings flex flex-col gap-gutter-lg min-w-0">
      <section className="flex flex-col gap-gutter-xs">
        <div className="flex items-center justify-between text-light-on-surface-variant">
          <h3 id="ss-who" className="font-label text-label-md">
            だれを映しますか？
          </h3>
          <span className="font-mono text-mono-sm tabular-nums">{count}件</span>
        </div>
        <div
          role="group"
          aria-labelledby="ss-who"
          data-row
          className="ss-scroll no-scrollbar flex items-center gap-gutter-sm py-gutter-sm"
        >
          <button
            type="button"
            aria-pressed={selection.person === null}
            onClick={() => onChange({ person: null })}
            className={chip(selection.person === null)}
          >
            <Icon name="groups" size={18} />
            全員
          </button>
          {people.map((member) => (
            <button
              key={member.id}
              type="button"
              aria-pressed={selection.person === member.id}
              onClick={() => onChange({ person: member.id })}
              className={`${chip(selection.person === member.id)} !pl-gutter-xs`}
            >
              <SafeImage
                src={member.avatar}
                alt=""
                fallbackLabel={member.shortName.slice(0, 1)}
                className="w-7 h-7 rounded-full object-cover overflow-hidden"
              />
              {member.shortName}
            </button>
          ))}
        </div>
      </section>

      <Card title="フレームの着せ替え">
        <Choices
          label="枠のテイスト"
          options={STYLES}
          chosen={settings.style}
          onChoose={(style) => onChange({ style })}
        />
        <Choices
          label="切り替え間隔"
          options={PHOTO_SECONDS.map((id) => ({ id, label: `${id}秒` }))}
          chosen={settings.photoSeconds}
          onChoose={(photoSeconds) => onChange({ photoSeconds })}
        />
        <div
          data-row
          className="flex items-center justify-between gap-gutter-sm mt-gutter-sm pt-gutter-md border-t border-light-outline-variant"
        >
          <div>
            <p id="ss-clock" className="font-body text-body-md text-light-on-surface">
              日付と時刻を表示
            </p>
            <p className="font-body text-body-sm text-light-on-surface-variant">
              フレーム上部にやさしい時計を表示します
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.clock}
            aria-labelledby="ss-clock"
            onClick={() => onChange({ clock: !settings.clock })}
            className={`tap inline-flex h-7 w-12 shrink-0 items-center rounded-full transition-colors duration-state-change ${
              settings.clock ? 'bg-light-primary' : 'bg-light-outline'
            }`}
          >
            <span
              className={`inline-block h-5 w-5 rounded-full bg-light-on-primary shadow transition-transform duration-state-change ${
                settings.clock ? 'translate-x-6' : 'translate-x-1'
              }`}
            />
          </button>
        </div>
      </Card>

      <Card title="映す思い出">
        <Choices
          label="いつの思い出"
          options={[
            { id: null, label: 'すべて' },
            ...years.map((id) => ({ id, label: `${id}年` })),
          ]}
          chosen={selection.year}
          onChoose={(year) => onChange({ year })}
        />
        <Choices
          label="順番"
          options={ORDERS}
          chosen={settings.order}
          onChoose={(order) => onChange({ order })}
        />
      </Card>
    </div>
  );
}

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-gutter-xs p-gutter-lg rounded-lg border border-light-outline-variant bg-light-surface-container-lowest shadow-sm min-w-0">
      <h3 className="font-title text-title-md text-light-on-surface">{title}</h3>
      {children}
    </section>
  );
}

interface ChoicesProps<T> {
  label: string;
  options: ReadonlyArray<{ id: T; label: string }>;
  chosen: T;
  onChoose: (id: T) => void;
}

/** One line. When there are many, like the years, they scroll sideways. */
function Choices<T extends string | number | null>({
  label,
  options,
  chosen,
  onChoose,
}: ChoicesProps<T>) {
  return (
    <div className="flex items-center justify-between gap-gutter-md">
      <span className="shrink-0 font-body text-body-md text-light-on-surface">{label}</span>
      <div
        role="group"
        aria-label={label}
        data-row
        className="ss-scroll no-scrollbar flex items-center gap-gutter-xs py-[6px] min-w-0"
      >
        {options.map((option) => (
          <button
            key={option.id}
            type="button"
            aria-pressed={option.id === chosen}
            onClick={() => onChoose(option.id)}
            className={`tap shrink-0 px-gutter-md py-[6px] rounded-full border font-label text-label-md whitespace-nowrap transition-colors duration-state-change ${
              option.id === chosen
                ? 'bg-light-primary border-light-primary text-light-on-primary'
                : 'bg-light-surface-container-low border-light-outline-variant text-light-on-surface-variant'
            }`}
          >
            {option.label}
          </button>
        ))}
      </div>
    </div>
  );
}

const chip = (on: boolean) =>
  `tap shrink-0 inline-flex items-center gap-[6px] h-9 px-gutter-md rounded-full border font-label text-label-md whitespace-nowrap transition-colors duration-state-change ${
    on
      ? 'bg-light-primary border-light-primary text-light-on-primary'
      : 'bg-light-surface-container-lowest border-light-outline-variant text-light-on-surface-variant'
  }`;
