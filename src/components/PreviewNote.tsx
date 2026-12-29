import type { PictureState } from '../utils/usePicture';
import { Icon } from './Icon';

/** For a tile of a video that has no preview. The first one to open it gets it made. */
export const NO_PREVIEW = 'プレビューはまだありません';

/**
 * making: being made right now, on this device.
 * loading: there is one, and it is on its way.
 * none: there is none, and nobody is making one.
 * unreachable: it did not load.
 */
export type PreviewStatus = 'making' | 'loading' | 'ready' | 'none' | 'unreachable';

/** Of a preview that is only shown here. */
export function previewStatus(url: string | null, picture: PictureState): PreviewStatus {
  if (url === null || picture === 'blank') return 'none';
  return picture === 'failed' ? 'unreachable' : picture;
}

const NOTES = {
  making: {
    icon: 'hourglass_top',
    title: 'プレビューを作成中です',
    hint: '再生ボタンを押すと、すぐに見られます。',
  },
  loading: { icon: 'hourglass_top', title: 'プレビューを読み込み中です', hint: null },
  none: {
    icon: 'movie',
    title: NO_PREVIEW,
    hint: '再生ボタンを押すと見られます。',
  },
  unreachable: {
    icon: 'movie',
    title: 'プレビューを表示できません',
    hint: '再生ボタンを押すと見られます。',
  },
  broken: { icon: 'error', title: 'この動画は再生できませんでした', hint: null },
  photo: { icon: 'hourglass_top', title: '写真を読み込み中です', hint: null },
  brokenPhoto: { icon: 'error', title: 'この写真は表示できませんでした', hint: null },
};

/**
 * Says why a video that has not played yet, or a photo, shows no picture. Over the upper part of it, so that
 * the browser's play button in the middle stays free, and taps go through to the video.
 */
export function PreviewNote({ about }: { about: keyof typeof NOTES }) {
  const { icon, title, hint } = NOTES[about];
  return (
    <div
      role="status"
      className={`pointer-events-none absolute inset-x-0 top-0 h-2/5 flex flex-col items-center justify-center gap-gutter-xs px-gutter-xl text-center text-light-inverse-on-surface ${
        about === 'loading' || about === 'photo' ? 'animate-late' : ''
      }`}
    >
      <Icon name={icon} size={24} className={about === 'making' ? 'animate-pulse' : ''} />
      <span className="font-title text-title-sm">{title}</span>
      {hint && <span className="font-body text-body-sm text-balance">{hint}</span>}
    </div>
  );
}
