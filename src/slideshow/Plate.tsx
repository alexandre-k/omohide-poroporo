import { useEffect, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { SafeImage } from '../components/SafeImage';
import { useFamily } from '../family';
import { useReactions } from '../reactions';
import { heartCount } from '../utils/reactions';
import { WallClock } from './Clock';
import { takenLabel, type SlideshowItem } from './items';

const ANSWER_MS = 4000;

/** Under the picture, on the mat: who posted it, when, who is in it, its hearts and its words. */
export function Plate({ item, withClock }: { item: SlideshowItem; withClock: boolean }) {
  const { byId } = useFamily();
  const people = item.people.flatMap((id) => byId.get(id)?.shortName ?? []).join('・');
  const { answer, ...heart } = useHeart(item.id);

  return (
    <div className="ss-plate" data-row>
      <div className="ss-who flex items-center gap-gutter-sm min-w-0">
        <SafeImage
          key={item.authorAvatar}
          src={item.authorAvatar}
          alt=""
          fallbackLabel={item.authorName.slice(0, 1)}
          className="ss-face w-9 h-9 rounded-full object-cover overflow-hidden ring-1 ring-light-outline-variant shrink-0"
        />
        <div className="min-w-0">
          <p className="ss-name font-title text-title-sm text-light-on-surface truncate">
            {item.authorName}
          </p>
          {answer ? (
            <p
              role="status"
              className={`ss-meta font-body text-body-sm truncate ${answer.failed ? 'text-light-error' : 'text-light-tertiary'}`}
            >
              {answer.text}
            </p>
          ) : (
            <p className="ss-meta font-body text-body-sm text-light-on-surface-variant truncate">
              {[takenLabel(item), people].filter(Boolean).join(' · ')}
            </p>
          )}
        </div>
      </div>
      <button
        type="button"
        aria-pressed={heart.given}
        aria-label={heart.count > 0 ? `ハート ${heart.count}件` : 'ハートを送る'}
        onClick={() => void heart.toggle()}
        className={`ss-heart tap inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border shrink-0 ${
          heart.given
            ? 'bg-light-primary border-light-primary text-light-on-primary'
            : 'bg-light-surface-container-low border-light-outline-variant text-light-primary'
        }`}
      >
        <Icon name="favorite" filled={heart.given} />
        {heart.count > 0 && (
          <span className="font-mono text-mono-sm tabular-nums">{heart.count}</span>
        )}
      </button>
      {withClock && <WallClock />}
      <p className="ss-caption font-body text-body-md text-light-on-surface">{item.caption}</p>
    </div>
  );
}

function useHeart(id: string) {
  const { store, reactions } = useReactions(id);
  const saving = useRef(false);
  const [answer, setAnswer] = useState<{ id: string; text: string; failed: boolean } | null>(null);
  // The frame may have run for days since it last asked.
  useEffect(() => store.refresh(id), [store, id]);
  useEffect(() => {
    if (!answer) return;
    const timer = setTimeout(() => setAnswer(null), ANSWER_MS);
    return () => clearTimeout(timer);
  }, [answer]);

  const given = reactions?.hearted ?? false;
  const toggle = async () => {
    // A double tap counts as one.
    if (saving.current) return;
    saving.current = true;
    try {
      await store.toggleHeart(id);
      setAnswer(given ? null : { id, text: 'あたたかいハートを送りました！', failed: false });
    } catch {
      setAnswer({ id, text: 'ハートを保存できませんでした', failed: true });
    } finally {
      saving.current = false;
    }
  };
  return {
    given,
    count: heartCount(reactions),
    toggle,
    answer: answer?.id === id ? answer : null,
  };
}
