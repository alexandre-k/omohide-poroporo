import { useRef } from 'react';
import { Icon } from '../components/Icon';
import { previewStatus } from '../components/PreviewNote';
import { PreviewVideo } from '../components/PreviewVideo';
import type { MomentItem } from '../types';
import { usePicture } from '../utils/usePicture';

interface SceneSheetProps {
  video: MomentItem;
  /** The second chosen before. */
  pick: number | undefined;
  isCover: boolean;
  /** Undefined: back to the scene the album finds by itself. */
  onPick: (second: number | undefined) => void;
  onCover: () => void;
  onClose: () => void;
}

const row =
  'w-full inline-flex items-center justify-center gap-gutter-xs px-gutter-lg py-gutter-sm rounded-full font-label text-label-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';

/** Chooses the scene of a video that the book shows large, and whether it goes on the cover. */
export function SceneSheet({ video, pick, isCover, onPick, onCover, onClose }: SceneSheetProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const picture = usePicture(video.imageUrl);

  return (
    <div className="fixed inset-0 z-10 bg-light-surface flex flex-col">
      <header className="px-page-margin py-gutter-md flex items-center gap-gutter-sm border-b border-light-outline-variant">
        <button
          type="button"
          autoFocus
          onClick={onClose}
          aria-label="戻る"
          className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-surface-container-lowest border border-light-outline-variant hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          <Icon name="arrow_back" size={20} />
        </button>
        <h3 className="font-headline text-headline-md">{video.shortDate}</h3>
      </header>
      <div className="relative flex-1 min-h-0 bg-light-inverse-surface">
        <PreviewVideo
          ref={videoRef}
          src={video.mediaUrl}
          poster={video.imageUrl}
          status={previewStatus(video.imageUrl, picture)}
          onLoadedMetadata={(e) => {
            if (pick !== undefined) e.currentTarget.currentTime = pick;
          }}
          className="w-full h-full object-contain"
        />
      </div>
      <footer className="px-page-margin py-gutter-lg flex flex-col items-center gap-gutter-sm">
        <div className="w-full max-w-sm flex flex-col gap-gutter-sm">
          <p className="font-body text-body-sm text-light-on-surface-variant text-center text-pretty">
            のせたい場面で動画を止めて、下のボタンを押してください。
          </p>
          <button
            type="button"
            onClick={() => {
              onPick(videoRef.current?.currentTime ?? 0);
              onClose();
            }}
            className={`${row} bg-light-primary text-light-on-primary hover:bg-light-primary-container`}
          >
            この場面を大きくのせる
          </button>
          {pick !== undefined && (
            <button
              type="button"
              onClick={() => {
                onPick(undefined);
                onClose();
              }}
              className={`${row} text-light-primary hover:underline`}
            >
              おまかせに戻す
            </button>
          )}
          <button
            type="button"
            disabled={isCover}
            onClick={() => {
              onCover();
              onClose();
            }}
            className={`${row} bg-light-surface-container-low text-light-primary border border-light-outline-variant hover:border-light-primary disabled:text-light-on-surface-variant disabled:hover:border-light-outline-variant`}
          >
            {isCover ? '表紙になっています' : '表紙にする'}
          </button>
        </div>
      </footer>
    </div>
  );
}
