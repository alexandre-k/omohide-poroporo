import { useState, type FormEvent } from 'react';
import { dayFromInput } from '../utils/dates';

interface TimelineSearchProps {
  text: string;
  onSearch: (text: string) => void;
  /** Resolves to false when there is no photo at all to go to. */
  onGoToDay: (day: Date) => Promise<boolean>;
}

const FIELD =
  'flex-1 min-w-0 h-11 px-gutter-md rounded-full bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant font-body text-base focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';
const SUBMIT =
  'shrink-0 h-11 px-gutter-lg rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container disabled:opacity-45 transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';
const LABEL = 'font-label text-label-md text-light-on-surface-variant';

export function TimelineSearch({ text, onSearch, onGoToDay }: TimelineSearchProps) {
  const [typed, setTyped] = useState(text);
  const [date, setDate] = useState('');
  const [going, setGoing] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const search = (e: FormEvent) => {
    e.preventDefault();
    onSearch(typed.trim());
  };

  const goToDay = async (e: FormEvent) => {
    e.preventDefault();
    const day = dayFromInput(date);
    if (!day) return;
    setGoing(true);
    setProblem(null);
    try {
      if (!(await onGoToDay(day))) setProblem('表示できる思い出がありません。');
    } catch {
      setProblem('移動できませんでした。通信状況を確認して、もう一度お試しください。');
    } finally {
      setGoing(false);
    }
  };

  return (
    <div className="flex flex-col gap-gutter-md p-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant">
      <form role="search" onSubmit={search} className="flex flex-col gap-gutter-xs">
        <label htmlFor="timeline-search-text" className={LABEL}>
          言葉でさがす
        </label>
        <div className="flex gap-gutter-sm">
          <input
            id="timeline-search-text"
            type="search"
            enterKeyHint="search"
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            placeholder="ひとこと・コメント・名前"
            className={FIELD}
          />
          <button type="submit" className={SUBMIT}>
            検索
          </button>
        </div>
      </form>

      <form onSubmit={(e) => void goToDay(e)} className="flex flex-col gap-gutter-xs">
        <label htmlFor="timeline-search-date" className={LABEL}>
          撮影日へ移動
        </label>
        <div className="flex gap-gutter-sm">
          <input
            id="timeline-search-date"
            type="date"
            value={date}
            onChange={(e) => setDate(e.target.value)}
            className={FIELD}
          />
          <button type="submit" disabled={!date || going} className={SUBMIT}>
            {going ? '移動中...' : '移動'}
          </button>
        </div>
      </form>

      {problem && (
        <p role="alert" className="font-body text-body-sm text-light-on-surface">
          {problem}
        </p>
      )}
      <p className="font-body text-body-sm text-light-on-surface-variant">
        画面の上で人を選ぶと、その人の思い出だけからさがせます。
      </p>
    </div>
  );
}
