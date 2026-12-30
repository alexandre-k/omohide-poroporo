import { useEffect, useRef, useState, type SyntheticEvent } from 'react';
import { fromServer, isFromDrive, noteTrouble, videoSource } from './device';

/** So long a video may stand still before it is tried the other way. */
const STILL_MS = 15_000;

type VideoEvent = SyntheticEvent<HTMLVideoElement>;

/**
 * Where a video comes from: Google Drive, and when it fails or stops there, the server, from the
 * same moment on. Give the handlers to the video.
 */
export function useVideoSource(url: string) {
  const [src, setSrc] = useState(() => videoSource(url));
  const direct = isFromDrive(src);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** What the video did when the change came. */
  const left = useRef<{ time: number; played: boolean } | null>(null);
  const relax = () => clearTimeout(timer.current);
  useEffect(() => relax, []);

  const change = (video: HTMLVideoElement, played: boolean) => {
    relax();
    left.current = { time: video.currentTime, played };
    setSrc(fromServer(src));
  };
  const watch = ({ currentTarget: video }: VideoEvent) => {
    relax();
    if (direct) timer.current = setTimeout(() => change(video, true), STILL_MS);
  };

  return {
    src,
    onPlay: watch,
    onWaiting: watch,
    onPause: relax,
    onTimeUpdate: (_: VideoEvent) => relax(),
    onError: ({ currentTarget: video }: VideoEvent) => {
      if (direct) change(video, !video.paused);
    },
    onLoadedMetadata: ({ currentTarget: video }: VideoEvent) => {
      if (left.current && left.current.time > 0) video.currentTime = left.current.time;
    },
    onPlaying: () => {
      relax();
      if (left.current && !direct) noteTrouble();
      left.current = null;
    },
    autoPlay: left.current?.played ?? false,
  };
}
