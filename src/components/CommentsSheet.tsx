import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { useReactions } from '../reactions';
import type { MomentComment } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

/** Same limit as the server. */
const MAX_COMMENT_CHARS = 500;

interface CommentsSheetProps {
  momentId: string;
  onClose: () => void;
}

export function CommentsSheet({ momentId, onClose }: CommentsSheetProps) {
  const { store, reactions } = useReactions(momentId);
  const [text, setText] = useState(() => store.drafts.get(momentId) ?? '');
  const [sending, setSending] = useState(false);
  const [failed, setFailed] = useState(false);
  const dialogRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const comments = reactions?.comments ?? [];

  useEffect(() => {
    const openedFrom = document.activeElement;
    dialogRef.current?.focus();
    return () => {
      if (openedFrom instanceof HTMLElement) openedFrom.focus();
    };
  }, []);

  // The newest comment is at the bottom.
  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [comments.length]);

  const changeText = (value: string) => {
    setText(value);
    store.drafts.set(momentId, value);
  };

  const handleSend = async () => {
    setSending(true);
    setFailed(false);
    try {
      await store.addComment(momentId, text.trim());
      changeText('');
    } catch {
      setFailed(true);
    } finally {
      setSending(false);
    }
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    // The full-screen view underneath turns the page on arrow keys and closes on Escape.
    e.stopPropagation();
    // Escape while typing Japanese only cancels the conversion.
    if (e.key === 'Escape' && !e.nativeEvent.isComposing) onClose();
  };

  return createPortal(
    <div
      className="fixed inset-0 z-[60] bg-light-on-surface/40 flex items-end sm:items-center justify-center"
      onClick={onClose}
      onKeyDown={handleKeyDown}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="comments-title"
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md max-h-[70dvh] bg-light-surface-container-lowest text-light-on-surface rounded-t-lg sm:rounded-lg shadow-xl flex flex-col animate-sheet-up focus:outline-none"
      >
        <header className="flex items-center justify-between gap-gutter-sm pl-gutter-lg pr-gutter-sm py-gutter-sm border-b border-light-outline-variant">
          <h2 id="comments-title" className="font-headline text-headline-sm">
            コメント
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="inline-flex items-center gap-gutter-xs h-12 px-gutter-md rounded-full font-label text-body-lg text-light-on-surface-variant hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <Icon name="close" size={22} />
            <span>閉じる</span>
          </button>
        </header>

        {comments.length === 0 ? (
          <p className="px-gutter-lg py-gutter-xl font-body text-body-lg text-light-on-surface-variant text-center">
            まだコメントはありません。
          </p>
        ) : (
          <ul
            ref={listRef}
            className="flex-1 min-h-0 overflow-y-auto overscroll-contain px-gutter-lg py-gutter-md flex flex-col gap-gutter-lg"
          >
            {comments.map((comment) => (
              <CommentRow
                key={comment.id}
                comment={comment}
                onDelete={() => store.deleteComment(momentId, comment.id)}
              />
            ))}
          </ul>
        )}

        <form
          className="flex flex-col gap-gutter-sm px-gutter-lg pt-gutter-md pb-[max(16px,env(safe-area-inset-bottom))] border-t border-light-outline-variant"
          onSubmit={(e) => {
            e.preventDefault();
            void handleSend();
          }}
        >
          {failed && (
            <p role="alert" className="font-body text-body-lg text-light-error">
              送れませんでした。もう一度「送る」を押してください。
            </p>
          )}
          <div className="flex items-end gap-gutter-sm">
            <textarea
              value={text}
              onChange={(e) => changeText(e.target.value)}
              rows={2}
              maxLength={MAX_COMMENT_CHARS}
              aria-label="コメント"
              placeholder="コメントを書く"
              className="flex-1 min-w-0 resize-none rounded-md border border-light-outline bg-light-surface-container-lowest px-gutter-md py-gutter-sm font-body text-body-lg placeholder:text-light-on-surface-variant focus:outline-none focus:ring-2 focus:ring-light-primary"
            />
            <button
              type="submit"
              disabled={sending || !text.trim()}
              className="shrink-0 h-12 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-body-lg hover:bg-light-primary-container disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
            >
              {sending ? '送信中' : '送る'}
            </button>
          </div>
        </form>
      </div>
    </div>,
    document.body,
  );
}

function CommentRow({
  comment,
  onDelete,
}: {
  comment: MomentComment;
  onDelete: () => Promise<void>;
}) {
  const [step, setStep] = useState<'shown' | 'asking' | 'deleting' | 'failed'>('shown');

  const handleDelete = async () => {
    setStep('deleting');
    try {
      await onDelete();
    } catch {
      setStep('failed');
    }
  };

  const textButton =
    'h-12 px-gutter-md rounded-full font-label text-body-md hover:bg-light-surface-container-low disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';

  return (
    <li className="flex items-start gap-gutter-md">
      <SafeImage
        src={comment.authorAvatar}
        alt=""
        fallbackLabel={comment.authorName.slice(0, 1)}
        className="w-10 h-10 rounded-full object-cover border border-light-outline-variant shrink-0"
      />
      <div className="flex-1 min-w-0">
        <div className="flex items-center justify-between gap-gutter-sm">
          <p className="min-w-0 font-body text-body-md text-light-on-surface-variant">
            <strong className="font-semibold text-light-on-surface">{comment.authorName}</strong>{' '}
            <span className="whitespace-nowrap">{comment.timestampLabel}</span>
          </p>
          {comment.canDelete && step === 'shown' && (
            <button
              type="button"
              onClick={() => setStep('asking')}
              aria-label={`${comment.authorName}のコメントを消す`}
              className={`${textButton} -my-gutter-md shrink-0 text-light-on-surface-variant`}
            >
              消す
            </button>
          )}
        </div>
        <p className="font-body text-body-lg whitespace-pre-wrap break-words">{comment.body}</p>
        {step !== 'shown' && (
          <div className="flex flex-wrap items-center gap-gutter-xs">
            <p role="alert" className="font-body text-body-md">
              {step === 'failed'
                ? '消せませんでした。もう一度お試しください。'
                : 'このコメントを消しますか？'}
            </p>
            <button
              type="button"
              disabled={step === 'deleting'}
              onClick={() => void handleDelete()}
              className={`${textButton} text-light-error`}
            >
              消す
            </button>
            <button
              type="button"
              disabled={step === 'deleting'}
              onClick={() => setStep('shown')}
              className={`${textButton} text-light-on-surface-variant`}
            >
              やめる
            </button>
          </div>
        )}
      </div>
    </li>
  );
}
