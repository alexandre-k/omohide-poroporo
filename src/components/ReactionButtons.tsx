import { useRef, useState } from 'react';
import { useReactions } from '../reactions';
import { heartCount } from '../utils/reactions';
import { Icon } from './Icon';

interface ReactionButtonsProps {
  momentId: string;
  onOpenComments: () => void;
  /** On the dark full-screen view, with words beside the icons. */
  fullScreen?: boolean;
}

export function ReactionButtons({
  momentId,
  onOpenComments,
  fullScreen = false,
}: ReactionButtonsProps) {
  const { store, reactions } = useReactions(momentId);
  const saving = useRef(false);
  const [failed, setFailed] = useState(false);

  const hearted = reactions?.hearted ?? false;
  const hearts = heartCount(reactions);
  const comments = reactions?.comments.length ?? 0;

  const handleHeart = async () => {
    // A double tap counts as one.
    if (saving.current) return;
    saving.current = true;
    setFailed(false);
    try {
      await store.toggleHeart(momentId);
    } catch {
      setFailed(true);
    } finally {
      saving.current = false;
    }
  };

  const button = `inline-flex items-center justify-center gap-gutter-sm min-w-12 h-12 rounded-full font-label text-body-lg transition-colors focus-visible:outline-none focus-visible:ring-2 ${
    fullScreen
      ? 'flex-1 px-gutter-md bg-light-inverse-on-surface/15 hover:bg-light-inverse-on-surface/25 focus-visible:ring-light-inverse-primary'
      : 'px-gutter-md hover:bg-light-surface-container-low focus-visible:ring-light-primary'
  }`;
  const plain = fullScreen ? 'text-light-inverse-on-surface' : 'text-light-on-surface-variant';
  const red = fullScreen ? 'text-light-inverse-primary' : 'text-light-primary';

  return (
    <div>
      <div className={`flex items-center ${fullScreen ? 'gap-gutter-md' : '-ml-gutter-md'}`}>
        <button
          type="button"
          aria-pressed={hearted}
          aria-label={hearts > 0 ? `ハート ${hearts}件` : 'ハートを送る'}
          onClick={() => void handleHeart()}
          className={`${button} ${hearted ? red : plain}`}
        >
          <Icon name="favorite" size={26} filled={hearted} />
          {fullScreen && <span>ハート</span>}
          {hearts > 0 && <span className="tabular-nums">{hearts}</span>}
        </button>
        <button
          type="button"
          aria-label={comments > 0 ? `コメント ${comments}件を見る` : 'コメントを書く'}
          onClick={onOpenComments}
          className={`${button} ${plain}`}
        >
          <Icon name="chat_bubble" size={24} />
          {fullScreen && <span>コメント</span>}
          {comments > 0 && <span className="tabular-nums">{comments}</span>}
        </button>
      </div>
      {failed && (
        <p role="alert" className={`font-body text-body-md ${fullScreen ? red : 'text-light-error'}`}>
          ハートを保存できませんでした。もう一度押してください。
        </p>
      )}
    </div>
  );
}
