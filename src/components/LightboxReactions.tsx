import { useCallback, useEffect, useState } from 'react';
import { useReactions } from '../reactions';
import { heartLine } from '../utils/reactions';
import { CommentsSheet } from './CommentsSheet';
import { ReactionButtons } from './ReactionButtons';

interface LightboxReactionsProps {
  momentId: string;
  startWithComments?: boolean;
}

/** Hearts and comments under the photo on the full-screen view. */
export function LightboxReactions({ momentId, startWithComments = false }: LightboxReactionsProps) {
  const { store, reactions } = useReactions(momentId);
  const [showComments, setShowComments] = useState(startWithComments);
  const closeComments = useCallback(() => setShowComments(false), []);

  // Others may have answered since the timeline was loaded.
  useEffect(() => store.refresh(momentId), [store, momentId]);

  const names = reactions && heartLine(reactions);

  return (
    <div className="flex flex-col gap-gutter-xs">
      <ReactionButtons
        momentId={momentId}
        onOpenComments={() => setShowComments(true)}
        fullScreen
      />
      {names && (
        <p className="font-body text-body-md text-light-inverse-on-surface/85 truncate">
          {names} がハートを送りました
        </p>
      )}
      {showComments && <CommentsSheet momentId={momentId} onClose={closeComments} />}
    </div>
  );
}
