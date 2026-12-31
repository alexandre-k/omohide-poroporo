import type { MediaType } from '../types';
import { countLabel } from '../upload/labels';

/** One photo or video, as the server tells it to someone outside the family. */
export interface SharedMoment {
  type: MediaType;
  image_url: string;
  media_url: string;
}

export interface SharedMoments {
  /** Unix seconds. The link opens nothing any more from then on. */
  expires_at: number;
  moments: SharedMoment[];
}

/** 「写真2枚と動画1本」 */
export function itemsLabel(items: { type: MediaType }[]): string {
  const videos = items.filter((item) => item.type === 'video').length;
  return countLabel(items.length - videos, videos);
}

/** 「1月28日 18:05」 in Japan, wherever the reader is. A link lives for hours, so with the time. */
export function endLabel(expiresAt: number): string {
  const end = new Date(expiresAt * 1000);
  const timeZone = 'Asia/Tokyo';
  const day = end.toLocaleDateString('ja-JP', { timeZone, month: 'long', day: 'numeric' });
  const time = end.toLocaleTimeString('ja-JP', {
    timeZone,
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  });
  return `${day} ${time}`;
}
