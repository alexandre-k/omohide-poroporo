import { useEffect, useRef, useState } from 'react';
import { api } from '../api/client';
import { useVideoSource } from '../direct/useVideoSource';
import type { MomentItem } from '../types';
import { LatePreview } from '../utils/latePreview';
import { createVideoPreview, drawFrame } from '../utils/media';
import { usePicture } from '../utils/usePicture';
import { previewStatus } from './PreviewNote';
import { PreviewVideo } from './PreviewVideo';

interface LightboxVideoProps {
  moment: MomentItem;
  onPreviewMade: (moment: MomentItem) => void;
}

const TOOLS = { fromFile: createVideoPreview, fromScreen: drawFrame, store: api.storePreview };

/** The open video. When it has no preview, or one that shows nothing, it gets one now. */
export function LightboxVideo({ moment, onPreviewMade }: LightboxVideoProps) {
  const { src, ...watching } = useVideoSource(moment.mediaUrl);
  const picture = usePicture(moment.imageUrl);
  const missing = picture === 'blank' || picture === 'failed';
  const [givenUp, setGivenUp] = useState(false);
  const late = useRef<LatePreview | null>(null);
  const made = useRef(false);

  const start = () => {
    // The one it got does not load either. Making more of them would not help.
    if (made.current) {
      setGivenUp(true);
      return;
    }
    const preview = new LatePreview(
      moment,
      TOOLS,
      (withPreview) => {
        made.current = true;
        onPreviewMade(withPreview);
      },
      () => setGivenUp(true),
    );
    late.current = preview;
    void preview.start();
  };
  const latest = useRef(start);
  latest.current = start;

  useEffect(() => {
    if (!missing) return;
    latest.current();
    return () => late.current?.stop();
  }, [missing]);

  return (
    <PreviewVideo
      // From another place, it is another video element.
      key={src}
      src={src}
      {...watching}
      poster={moment.imageUrl}
      status={missing && !givenUp ? 'making' : previewStatus(moment.imageUrl, picture)}
      onTimeUpdate={(e) => {
        watching.onTimeUpdate(e);
        void late.current?.offer(e.currentTarget);
      }}
      className="w-full h-full lg:max-w-5xl object-contain"
    />
  );
}
