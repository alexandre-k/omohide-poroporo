import type { MediaType } from '../types';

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

/** 「写真2枚・動画1本」 */
export function countLabel(items: { type: MediaType }[]): string {
  const videos = items.filter((item) => item.type === 'video').length;
  const photos = items.length - videos;
  return [photos > 0 && `写真${photos}枚`, videos > 0 && `動画${videos}本`]
    .filter(Boolean)
    .join('・');
}

/** 「1月28日」, wherever the reader is. */
export function lastDayLabel(expiresAt: number): string {
  return new Date(expiresAt * 1000).toLocaleDateString('ja-JP', {
    timeZone: 'Asia/Tokyo',
    month: 'long',
    day: 'numeric',
  });
}
