import { useState } from 'react';
import { fromServer, isFromDrive } from '../direct/device';
import type { MomentItem } from '../types';
import { screenCopies } from '../utils/screenCopy';
import { useZoomed } from '../utils/useZoomed';
import { PreviewNote } from './PreviewNote';
import { SafeImage } from './SafeImage';

/**
 * The small picture from the timeline fills the wait for the photo, and stands in for one that this
 * browser cannot show. The photo is the copy in the size of a screen when there is one. The
 * original comes on top when someone zooms in.
 */
export function LightboxPhoto({ moment }: { moment: MomentItem }) {
  const [failed, setFailed] = useState(false);
  const [seen, setSeen] = useState(false);
  const [copyFailed, setCopyFailed] = useState(false);
  const [original, setOriginal] = useState(moment.mediaUrl);
  const zoomed = useZoomed();
  const copy = copyFailed ? undefined : moment.screenUrl;
  const layer = 'absolute inset-0 w-full h-full object-contain';
  return (
    <div className="relative w-full h-full lg:max-w-5xl">
      <SafeImage
        src={moment.imageUrl}
        alt={failed ? moment.title : ''}
        onLoad={() => setSeen(true)}
        className={layer}
      />
      {!failed && (
        <img
          src={copy ?? original}
          alt={moment.title}
          referrerPolicy="no-referrer"
          onLoad={(e) => {
            setSeen(true);
            if (!moment.screenUrl) {
              void screenCopies.fromScreen(moment.id, original, e.currentTarget);
            }
          }}
          onError={() => {
            if (copy) setCopyFailed(true);
            else if (isFromDrive(original)) setOriginal(fromServer(original));
            else setFailed(true);
          }}
          className={layer}
        />
      )}
      {copy && zoomed && (
        <img
          src={original}
          alt=""
          referrerPolicy="no-referrer"
          onError={(e) => {
            if (isFromDrive(original)) setOriginal(fromServer(original));
            else e.currentTarget.hidden = true;
          }}
          className={layer}
        />
      )}
      {!seen && !failed && <PreviewNote about="photo" />}
    </div>
  );
}
