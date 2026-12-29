import { useState } from 'react';
import { changeError, type MomentChange } from '../api/client';
import { useFamily } from '../family';
import type { MemberId, MomentItem } from '../types';
import { Dialog } from './Dialog';
import { SafeImage } from './SafeImage';

interface EditMomentModalProps {
  moment: MomentItem;
  onSave: (change: MomentChange) => Promise<void>;
  onClose: () => void;
}

/** What `<input type="datetime-local">` takes: the time on this device's clock. */
function toLocalInput(ms: number): string {
  const date = new Date(ms);
  return new Date(ms - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

export function EditMomentModal({ moment, onSave, onClose }: EditMomentModalProps) {
  const { members } = useFamily();
  const initialDate = toLocalInput(moment.capturedAt);
  const [caption, setCaption] = useState(moment.caption);
  const [people, setPeople] = useState<MemberId[]>(moment.people);
  const [date, setDate] = useState(initialDate);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const togglePerson = (id: MemberId) => {
    setPeople((prev) => (prev.includes(id) ? prev.filter((p) => p !== id) : [...prev, id]));
  };

  const peopleChanged =
    people.length !== moment.people.length || people.some((id) => !moment.people.includes(id));
  // Only what was changed is sent, so that two people editing at once undo less of each other.
  const change: MomentChange = {};
  if (caption.trim() !== moment.caption) change.caption = caption.trim();
  if (peopleChanged) change.people = people;
  if (date !== initialDate) change.captured_at = Math.floor(new Date(date).getTime() / 1000);
  const canSave = Object.keys(change).length > 0 && people.length > 0 && date !== '';

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!canSave || busy) return;
    setBusy(true);
    setError(null);
    try {
      await onSave(change);
      onClose();
    } catch (err) {
      setError(changeError(err, '保存できませんでした。もう一度お試しください。'));
      setBusy(false);
    }
  };

  const fieldClass =
    'w-full rounded-md bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-gutter-sm font-body text-body-lg text-light-on-surface focus:outline-none focus:ring-2 focus:ring-light-primary';
  const labelClass = 'font-label text-label-md text-light-on-surface-variant';

  return (
    <Dialog titleId="edit-moment-title" busy={busy} onClose={onClose}>
      <form onSubmit={(e) => void handleSubmit(e)} className="flex flex-col gap-gutter-lg">
        <div className="flex items-center gap-gutter-md">
          <SafeImage
            src={moment.imageUrl}
            alt={moment.title}
            className="w-14 h-14 rounded object-cover border border-light-outline-variant shrink-0"
          />
          <h2
            id="edit-moment-title"
            className="font-headline text-headline-sm text-light-on-surface"
          >
            {moment.type === 'video' ? '動画の情報を編集' : '写真の情報を編集'}
          </h2>
        </div>

        <label className="flex flex-col gap-gutter-xs">
          <span className={labelClass}>ひとこと</span>
          <textarea
            value={caption}
            onChange={(e) => setCaption(e.target.value)}
            rows={3}
            className={`${fieldClass} resize-none`}
          />
        </label>

        <fieldset className="flex flex-col gap-gutter-sm">
          <legend className={`${labelClass} mb-gutter-sm`}>写っている人</legend>
          <div className="flex flex-wrap gap-gutter-sm">
            {members.map((member) => {
              const active = people.includes(member.id);
              return (
                <button
                  key={member.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => togglePerson(member.id)}
                  className={`px-gutter-lg py-gutter-sm rounded-full border font-label text-label-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    active
                      ? 'bg-light-primary text-light-on-primary border-light-primary'
                      : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:border-light-primary'
                  }`}
                >
                  {member.shortName}
                </button>
              );
            })}
          </div>
          {people.length === 0 && (
            <p className="font-body text-body-sm text-light-error">1人以上選んでください。</p>
          )}
        </fieldset>

        <label className="flex flex-col gap-gutter-xs">
          <span className={labelClass}>日時</span>
          <input
            type="datetime-local"
            value={date}
            max={toLocalInput(Date.now())}
            onChange={(e) => setDate(e.target.value)}
            className={fieldClass}
          />
        </label>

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
            disabled={!canSave || busy}
            className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            {busy ? '保存中...' : '保存'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
