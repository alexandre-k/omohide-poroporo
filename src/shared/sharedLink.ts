import type { MediaType } from '../types';
import { countLabel } from '../upload/labels';

/** One photo or video, as the server tells it to someone outside the family. */
export interface SharedMoment {
  type: MediaType;
  image_url: string;
  media_url: string;
}

export interface SharedMoments {
  /** Unix seconds: the end of the link's last day in Japan. */
  expires_at: number;
  moments: SharedMoment[];
}

/** 「写真2枚と動画1本」 */
export function itemsLabel(items: { type: MediaType }[]): string {
  const videos = items.filter((item) => item.type === 'video').length;
  return countLabel(items.length - videos, videos);
}

/** 「1月28日」, wherever the reader is. */
export function lastDayLabel(expiresAt: number): string {
  return new Date(expiresAt * 1000).toLocaleDateString('ja-JP', {
    timeZone: 'Asia/Tokyo',
    month: 'long',
    day: 'numeric',
  });
}
