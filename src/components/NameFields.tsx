export interface NamesInput {
  shortName: string;
  fullName: string;
}

interface NameFieldsProps {
  value: NamesInput;
  onChange: (value: NamesInput) => void;
}

const FIELD =
  'w-full rounded-md border border-light-outline-variant bg-light-surface-container-lowest h-12 px-gutter-md font-body text-body-lg text-light-on-surface focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary';

/** What the album calls a person, and their full name for whoever wants to give it. */
export function NameFields({ value, onChange }: NameFieldsProps) {
  return (
    <div className="flex flex-col gap-gutter-lg">
      <label className="flex flex-col gap-gutter-xs">
        <span className="font-title text-title-sm text-light-on-surface">呼び名</span>
        <input
          type="text"
          autoComplete="off"
          maxLength={20}
          value={value.shortName}
          onChange={(e) => onChange({ ...value, shortName: e.target.value })}
          placeholder="例：おばあちゃん"
          className={FIELD}
        />
        <span className="font-body text-body-sm text-light-on-surface-variant">
          アルバムでは、この名前で表示されます。
        </span>
      </label>
      <label className="flex flex-col gap-gutter-xs">
        <span className="font-title text-title-sm text-light-on-surface">
          フルネーム
          <span className="font-body text-body-sm text-light-on-surface-variant">
            （なくてもかまいません）
          </span>
        </span>
        <input
          type="text"
          autoComplete="off"
          maxLength={40}
          value={value.fullName}
          onChange={(e) => onChange({ ...value, fullName: e.target.value })}
          className={FIELD}
        />
      </label>
    </div>
  );
}
