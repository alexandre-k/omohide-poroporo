import type { MomentPager } from './utils/momentPages';

export type MemberId = string;

export type ScreenId = 'login' | 'timeline' | 'albums' | 'upload' | 'notifications' | 'family';

export type MediaType = 'photo' | 'video';

export interface FamilyMember {
  id: MemberId;
  shortName: string;
  avatar: string;
  coverImage: string;
  albumLink: string;
  photoCount: number;
  videoCount: number;
  /** May add, change and remove people. */
  isOwner: boolean;
}

export interface Family {
  name: string;
  members: FamilyMember[];
  momentCount: number;
  /** Google Drive keeps a deleted file in its trash for a while. S3 does not. */
  storesInDrive: boolean;
}

/** 'album': has an album but no login, like a small child. */
export type FamilyRole = 'owner' | 'member' | 'album';

/** Somebody in the family, as owners see them on the family screen. */
export interface Person {
  id: MemberId;
  shortName: string;
  /** Empty when nobody gave one. */
  fullName: string;
  /** How the short name is read, in hiragana. Empty when nobody gave it or it is in kana anyway. */
  reading: string;
  role: FamilyRole;
  avatar: string;
  /** Has logged in with LINE and picked this name. */
  joined: boolean;
  /** Something in the album or a login belongs to them, so they can be put back. */
  leavesTraces: boolean;
  /** How many links stop working when they are removed. */
  shareLinks: number;
}

export interface People {
  members: Person[];
  removed: Person[];
}

export interface JoinOption {
  id: MemberId;
  short_name: string;
  full_name: string;
  /** Someone else's LINE account already joined as this person. */
  taken: boolean;
}

export interface MomentItem {
  id: string;
  dayGroup: string;
  daySubtitle: string;
  time: string;
  fullDateLabel: string;
  shortDate: string;
  authorId: MemberId;
  authorName: string;
  authorAvatar: string;
  people: MemberId[];
  type: MediaType;
  duration?: string;
  title: string;
  caption: string;
  /** The small preview picture. Null for a video that has none. */
  imageUrl: string | null;
  /** The original. */
  mediaUrl: string;
  /** The photo in the size of a screen, once there is that. */
  screenUrl?: string;
  shareLink: string;
  /** Milliseconds, like `createdAt`: when it was taken, and when it was added to the album. */
  capturedAt: number;
  createdAt: number;
  /** False: nobody knows when it was taken, and `capturedAt` is only good to sort by. */
  dateKnown: boolean;
  /** Where it was taken, when the file says so. */
  place?: Place;
  /** The phone or camera, like "iPhone 15 Pro". */
  camera?: string;
}

export interface Place {
  /** Like 京都府 京都市左京区, or フランス パリ. */
  name: string;
  /** To about a kilometre. */
  latitude: number;
  longitude: number;
}

export interface MomentComment {
  id: string;
  authorName: string;
  authorAvatar: string;
  body: string;
  timestampLabel: string;
  canDelete: boolean;
}

export interface Reactions {
  /** The signed-in person gave a heart. */
  hearted: boolean;
  /** Everyone else who did. */
  heartNames: string[];
  comments: MomentComment[];
}

export interface NotificationItem {
  id: string;
  /** A new photo, or an answer to the signed-in person's own photo. */
  kind: 'added' | 'comment' | 'hearts';
  momentId?: string;
  authorName: string;
  authorAvatar: string;
  targetLabel: string;
  mediaLabel: string;
  timestampLabel: string;
  thumbnailUrl: string;
  comment?: string;
  /** How many gave a heart besides the author. */
  otherHearts: number;
  unread: boolean;
  canDelete: boolean;
}

export interface SubscriberDevice {
  id: string;
  name: string;
  roleLabel: string;
  avatar: string;
  enabled: boolean;
  notifyLine?: boolean;
  notifyNtfy?: boolean;
  /** LINE messages with photos from the same date in past years. */
  notifyMemories: boolean;
}

export interface ShareSheetPayload {
  title: string;
  subtitle: string;
  /** Null: the server could not make one, and `subtitle` says so. */
  link: string | null;
  /** Sent along with the link. */
  message: string;
  thumbnails: Array<{ url: string | null; alt: string; type?: MediaType }>;
}

export interface LightboxPayload {
  moment: MomentItem;
  /** The list to page through. A post that isn't loaded in it is shown on its own. */
  pager: MomentPager;
  titleOverride?: string;
  showComments?: boolean;
}

/** What the confirmation says, and what happens once it is given. */
export interface DeleteRequest {
  title: string;
  details: string[];
  confirmLabel: string;
  /** While it runs. Without it: 削除中... */
  busyLabel?: string;
  /** Takes nothing away, so the button is not red. */
  harmless?: boolean;
  /** Throws an error whose message is meant for the person. */
  run: () => Promise<void>;
}

export interface ToastBanner {
  title: string;
  subtitle: string;
  actionLabel?: string;
  onAction?: () => void;
}
