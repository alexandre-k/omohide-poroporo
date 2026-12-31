import { useState } from 'react';
import type { PersonInput } from '../api/client';
import type { FamilyRole, Person } from '../types';
import { Dialog } from './Dialog';
import { Icon } from './Icon';
import { NameFields } from './NameFields';

const ROLES: Array<{ id: FamilyRole; label: string; means: string }> = [
  { id: 'member', label: 'ログインする', means: '写真や動画を見たり、追加したりできます。' },
  {
    id: 'album',
    label: 'ログインしない',
    means: '小さな子どもなどに。アルバムだけを用意します。',
  },
  {
    id: 'owner',
    label: 'オーナー',
    means: 'ログインして、家族の追加や、みんなの写真の編集・削除もできます。',
  },
];

interface PersonModalProps {
  /** Null: somebody new. */
  person: Person | null;
  isMe: boolean;
  onSave: (input: PersonInput) => Promise<void>;
  onRemove: () => void;
  onClose: () => void;
}

export function PersonModal({ person, isMe, onSave, onRemove, onClose }: PersonModalProps) {
  const [names, setNames] = useState({
    shortName: person?.shortName ?? '',
    fullName: person?.fullName ?? '',
    reading: person?.reading ?? '',
  });
  const [role, setRole] = useState<FamilyRole>(person?.role ?? 'member');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Until somebody joins, everyone with the invite code can pick the name.
  const canBeOwner = person !== null && (person.joined || person.role === 'owner');
  const unchanged =
    person !== null &&
    names.shortName === person.shortName &&
    names.fullName === person.fullName &&
    names.reading === person.reading &&
    role === person.role;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await onSave({
        short_name: names.shortName,
        full_name: names.fullName,
        reading: names.reading,
        role,
      });
      onClose();
    } catch (err) {
      setError(
        err instanceof Error ? err.message : '保存できませんでした。もう一度お試しください。',
      );
      setBusy(false);
    }
  };

  return (
    <Dialog titleId="person-title" busy={busy} onClose={onClose}>
      <form onSubmit={(e) => void handleSubmit(e)} className="flex flex-col gap-gutter-lg">
        <h2 id="person-title" className="font-headline text-headline-sm text-light-on-surface">
          {person ? `${person.shortName}の情報を編集` : '家族を追加'}
        </h2>

        <NameFields value={names} onChange={setNames} />

        {isMe ? (
          <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
            あなたはオーナーです。オーナーをやめるときや、家族から抜けるときは、ほかのオーナーに頼んでください。
          </p>
        ) : (
          <fieldset role="radiogroup" className="flex flex-col gap-gutter-sm">
            <legend className="font-title text-title-sm text-light-on-surface mb-gutter-sm">
              アルバムの使い方
            </legend>
            {ROLES.filter((option) => option.id !== 'owner' || canBeOwner).map((option) => {
              const active = role === option.id;
              return (
                <button
                  key={option.id}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  onClick={() => setRole(option.id)}
                  className={`flex items-center justify-between gap-gutter-md px-gutter-md py-gutter-sm rounded-md border text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    active
                      ? 'border-light-primary bg-light-surface-container-low'
                      : 'border-light-outline-variant bg-light-surface-container-lowest hover:bg-light-surface-container-low'
                  }`}
                >
                  <span className="flex flex-col min-w-0">
                    <span className="font-title text-title-md text-light-on-surface">
                      {option.label}
                    </span>
                    <span className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                      {option.means}
                    </span>
                  </span>
                  <Icon
                    name={active ? 'check_circle' : 'radio_button_unchecked'}
                    size={24}
                    filled={active}
                    className={active ? 'text-light-primary' : 'text-light-outline'}
                  />
                </button>
              );
            })}
            {!canBeOwner && (
              <p className="font-body text-body-sm text-light-on-surface-variant">
                オーナーには、参加したあとで変えられます。
              </p>
            )}
            {person?.joined && role === 'album' && (
              <p role="status" className="font-body text-body-sm text-light-error text-pretty">
                保存すると、{person.shortName}
                はすぐにログアウトされ、お知らせも届かなくなります。{person.shortName}
                が作った共有リンクも使えなくなります。
              </p>
            )}
          </fieldset>
        )}

        {error && (
          <p role="alert" className="font-body text-body-md text-light-error text-pretty">
            {error}
          </p>
        )}

        <div className="flex gap-gutter-sm">
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:border-light-primary disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            キャンセル
          </button>
          <button
            type="submit"
            disabled={busy || unchanged || names.shortName.trim() === ''}
            className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            {busy ? '保存中...' : person ? '保存' : '追加'}
          </button>
        </div>

        {person && !isMe && (
          <button
            type="button"
            disabled={busy}
            onClick={onRemove}
            className="self-center h-11 px-gutter-lg rounded-full text-light-error font-label text-label-md hover:underline disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-error"
          >
            家族から外す
          </button>
        )}
      </form>
    </Dialog>
  );
}
