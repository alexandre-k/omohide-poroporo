import { useState, type ComponentProps } from 'react';
import { PreviewNote, type PreviewStatus } from './PreviewNote';

interface PreviewVideoProps extends Omit<ComponentProps<'video'>, 'poster'> {
  /** The preview picture, unless there is none to show. */
  poster: string | null | undefined;
  status: PreviewStatus;
}

/**
 * A video to play, with a word in place of the black that a phone shows until it has a picture:
 * an iPhone loads none by itself before the video plays. Fills the box around it, which has to
 * be `relative`. Give it a `key` when the video changes.
 */
export function PreviewVideo({ poster, status, ...video }: PreviewVideoProps) {
  const [state, setState] = useState<'waiting' | 'seen' | 'broken'>('waiting');
  const seen = () => setState('seen');
  return (
    <>
      <video
        controls
        playsInline
        {...video}
        poster={(status === 'loading' || status === 'ready') && poster ? poster : undefined}
        onLoadedData={(e) => {
          seen();
          video.onLoadedData?.(e);
        }}
        onPlaying={(e) => {
          seen();
          video.onPlaying?.(e);
        }}
        onError={(e) => {
          setState('broken');
          video.onError?.(e);
        }}
      />
      {state === 'broken' ? (
        <PreviewNote about="broken" />
      ) : (
        state === 'waiting' && status !== 'ready' && <PreviewNote about={status} />
      )}
    </>
  );
}
