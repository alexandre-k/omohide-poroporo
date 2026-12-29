import type { BatchResult, UploadItem } from './queue';
import type { TakenAt } from './takenAt';

/** 「写真12枚と動画2本」, in the same words as the notification. */
export function countLabel(photos: number, videos: number): string {
  return [photos && `写真${photos}枚`, videos && `動画${videos}本`].filter(Boolean).join('と');
}

export function notificationLabel(
  { notification }: BatchResult,
  subscribers: number,
): string {
  switch (notification) {
    case 'told':
      return `登録済みの家族${subscribers}人に、まとめて1回だけ通知しました`;
    case 'later':
      return '通知はまだ送れていません。つながりしだい、自動で送ります';
    case 'earlier':
      return '通知は先ほど送ったので、もう一度は送っていません';
    case 'off':
      return '通知を送信せずに追加しました';
  }
}

export function durationLabel(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

const day = new Intl.DateTimeFormat('ja-JP', {
  timeZone: 'Asia/Tokyo',
  year: 'numeric',
  month: 'numeric',
  day: 'numeric',
});
const dayAndTime = new Intl.DateTimeFormat('ja-JP', {
  timeZone: 'Asia/Tokyo',
  year: 'numeric',
  month: 'long',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
});

/** With a question mark when the camera did not write it. */
export function shortDate({ at, source }: TakenAt): string {
  return `${day.format(at * 1000)}${source === 'file' ? '？' : ''}`;
}

export function longDate({ at, source }: TakenAt): string {
  const date = dayAndTime.format(at * 1000);
  return source === 'camera'
    ? `撮影日 ${date}`
    : `撮影日が記録されていないため、ファイルの日付を使います：${date}`;
}

const megabytes = (bytes: number) => (bytes / 1_000_000).toFixed(1);

export interface Progress {
  label: string;
  percent: number;
  /** Nothing to measure right now, but something is happening. */
  waiting: boolean;
}

/** `paused`: without a connection. How far it got stays on the screen. */
export function sendProgress(items: UploadItem[], paused = false): Progress | null {
  if (items.some((i) => i.status === 'checking')) {
    const label = 'もうアルバムにあるものがないか、調べています…';
    return { label: paused ? '待っています…' : label, percent: 2, waiting: !paused };
  }
  const active = items.filter((i) => i.status !== 'failed');
  if (!active.some((i) => i.status === 'waiting' || i.status === 'sending')) return null;
  const total = active.reduce((sum, i) => sum + i.file.size, 0);
  const sent = active.reduce((sum, i) => sum + i.sentBytes, 0);
  const arrived = active.filter((i) => i.status === 'sent' || i.status === 'posting').length;
  return {
    label: `${paused ? '待っています…' : '送信中…'} ${arrived} / ${active.length}件（${megabytes(sent)} / ${megabytes(total)} MB）`,
    percent: Math.max(2, Math.floor((sent / Math.max(1, total)) * 100)),
    waiting: !paused && (sent === 0 || sent === total),
  };
}
