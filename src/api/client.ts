import { endLabel, type SharedMoments } from '../shared/sharedLink';
import type {
  Family,
  FamilyMember,
  FamilyRole,
  JoinOption,
  MediaType,
  MemberId,
  MomentItem,
  NotificationItem,
  People,
  Person,
  Reactions,
  SubscriberDevice,
} from '../types';
import type { FileKey } from '../upload/encrypt';
import { fromDrive } from '../direct/device';
import { mapSlideshowItem, type SlideshowItemDto } from '../slideshow/items';
import { formatDuration, formatMomentDates } from '../utils/dates';
import { needsOriginal } from '../utils/screenSize';
import type { Direction, MomentPage, MomentQuery } from '../utils/momentPages';

const API_BASE = (import.meta.env.VITE_API_BASE_URL ?? '').replace(/\/$/, '');

export function apiUrl(path: string): string {
  if (path.startsWith('http://') || path.startsWith('https://')) {
    return path;
  }
  return `${API_BASE}${path}`;
}

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

const REQUEST_TIMEOUT_MS = 30_000;
/** How long an upload may go without a byte leaving the device. */
const UPLOAD_STALL_MS = 60_000;
/** How long the server may take to answer once it has everything. */
const UPLOAD_ANSWER_MS = 180_000;

/** What to tell the person when a change was refused. The server's own words are English. */
export function changeError(err: unknown, fallback: string): string {
  if (err instanceof ApiError) {
    if (err.status === 403) return '投稿した本人か、オーナーだけが変更できます。';
    if (err.status === 404) return 'すでに削除されています。';
    if (err.status === 401) return 'もう一度ログインしてください。';
    return fallback;
  }
  // `requestJson` words these for the person already.
  return err instanceof Error ? err.message : fallback;
}

export async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const timeout = new AbortController();
  const timer = setTimeout(() => timeout.abort(), REQUEST_TIMEOUT_MS);
  try {
    return await readJson<T>(
      await fetch(apiUrl(path), {
        ...init,
        signal: timeout.signal,
        credentials: 'include',
        headers: {
          ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
          ...init?.headers,
        },
      }),
    );
  } catch (err) {
    if (err instanceof ApiError) throw err;
    throw new Error(
      timeout.signal.aborted
        ? 'サーバーから応答がありません。もう一度お試しください。'
        : 'サーバーに接続できませんでした。通信状況を確認してください。',
    );
  } finally {
    clearTimeout(timer);
  }
}

async function readJson<T>(res: Response): Promise<T> {
  if (!res.ok) {
    const data = (await res.json().catch(() => null)) as { error?: string } | null;
    throw new ApiError(res.status, errorText(res.status, data?.error));
  }
  return (await res.json()) as T;
}

/** What the family reads. The server's own words are used only when they are in Japanese. */
export function errorText(status: number, serverText?: string): string {
  if (serverText && /[\u3040-\u30ff]/.test(serverText)) return serverText;
  switch (status) {
    case 401:
      return 'ログインの有効期限が切れました。もう一度ログインしてください。';
    case 403:
      return 'この操作をする権限がありません。';
    case 404:
      return '見つかりませんでした。すでに削除された可能性があります。';
    case 413:
      return 'ファイルが大きすぎて送れませんでした。';
    case 429:
      return '回数が多すぎます。しばらく待ってからお試しください。';
    default:
      return status >= 500
        ? `サーバーで問題が起きました（${status}）。しばらく待ってからお試しください。`
        : `うまくいきませんでした（${status}）。もう一度お試しください。`;
  }
}

export interface NotificationChannels {
  line_messaging: boolean;
  ntfy: boolean;
}

export interface AuthMeResponse {
  authenticated: boolean;
  needs_onboarding: boolean;
  storage_backend: string;
  notifications: NotificationChannels;
  /** Whether this person's devices may load encrypted files from Google Drive themselves. */
  direct_reading: boolean;
  line_profile: { display_name: string; picture_url: string } | null;
  member: {
    id: MemberId;
    short_name: string;
    full_name: string;
    role: string;
    avatar_url: string;
  } | null;
}

interface MemberDto {
  id: MemberId;
  short_name: string;
  full_name: string;
  avatar: string;
  cover_image: string;
  album_link: string;
  photo_count: number;
  video_count: number;
  subscribed: boolean;
  is_owner: boolean;
}

interface PersonDto {
  id: MemberId;
  short_name: string;
  full_name: string;
  reading: string;
  role: FamilyRole;
  avatar: string;
  joined: boolean;
  leaves_traces: boolean;
  share_links: number;
}

interface PeopleDto {
  members: PersonDto[];
  removed: PersonDto[];
}

export interface PersonInput {
  short_name: string;
  full_name: string;
  reading: string;
  role: FamilyRole;
}

export interface FamilyResponse {
  family_name: string;
  storage_backend: string;
  moment_count: number;
  members: MemberDto[];
}

interface MomentDto {
  id: string;
  author_id: MemberId;
  author_name: string;
  author_avatar: string;
  people: MemberId[];
  type: MediaType;
  duration_sec?: number | null;
  title: string;
  caption: string;
  image_url: string;
  has_preview: boolean;
  media_url: string;
  screen_url: string | null;
  captured_at: number;
  date_known: boolean;
  created_at: number;
  place: string | null;
  latitude: number | null;
  longitude: number | null;
  camera: string | null;
}

interface MomentPageDto {
  moments: MomentDto[];
  next_cursor: string | null;
  newer_cursor: string | null;
  total: number | null;
  newer: number | null;
}

/** What is sent stays as it is unless it is named here. */
export interface MomentChange {
  caption?: string;
  people?: MemberId[];
  captured_at?: number;
}

/** What deleting an album would take along, counted by the server. */
export interface AlbumDeletionPreview {
  photos: number;
  videos: number;
  kept: number;
  share_links: number;
  version: string;
}

interface ShareDto {
  token: string;
  album_name: string | null;
  item_count: number;
  created_by_name: string;
  created_at: number;
  expires_at: number;
}

export interface ShareLink {
  token: string;
  /** Set when the link opens a whole album. */
  albumName?: string;
  itemCount: number;
  createdByName: string;
  createdLabel: string;
  /** 「1月28日 18:05」 */
  endLabel: string;
}

interface ReactionsDto {
  hearted: boolean;
  heart_names: string[];
  comments: Array<{
    id: string;
    author_name: string;
    author_avatar: string;
    body: string;
    can_delete: boolean;
    created_at: number;
  }>;
}

interface OnThisDayDto {
  /** Like 2026-12-29. */
  day: string;
  years: Array<{ year: number; years_ago: number; moments: MomentDto[] }>;
}

export interface OnThisDay {
  title: string;
  items: Array<{ moment: MomentItem; yearsAgoLabel: string }>;
}

interface NotificationDto {
  id: string;
  kind: NotificationItem['kind'];
  moment_id?: string | null;
  author_name: string;
  author_avatar: string;
  target_label: string;
  media_label: string;
  thumbnail_url: string;
  comment?: string | null;
  other_hearts: number;
  unread: boolean;
  can_delete: boolean;
  created_at: number;
}

interface SubscriberDto {
  id: string;
  name: string;
  role_label: string;
  avatar: string;
  enabled: boolean;
  notify_line: boolean;
  notify_ntfy: boolean;
  notify_memories: boolean;
}

export interface UploadTarget {
  /** direct: straight to Google Drive; see `sendFile`. */
  mode: 'proxy' | 'presigned_put' | 'direct';
  upload_url: string;
  content_type?: string;
  /** Takes the file as it is, also when `encryption` is set. */
  fallback_url?: string;
  /** Google gets the file encrypted. */
  encryption?: FileKey;
}

export interface ResumeUploadResponse {
  stored: boolean;
  received: number;
  upload_url: string | null;
}

export interface InitUploadResponse {
  upload_id: string;
  backend: string;
  media: UploadTarget;
  thumb: UploadTarget | null;
}

export interface PickedFile {
  size_bytes: number;
  media_type: MediaType;
  /** Only when the camera wrote it. */
  captured_at?: number;
}

/** What the album has that may be the same as one picked file. */
export interface DuplicateMatches {
  same_size: Array<{ image_url: string; md5: string }>;
  same_time: Array<{ image_url: string; duration_sec: number | null }>;
}

/** Something that stays broken, in the server's own Japanese. */
export interface Problem {
  id: string;
  title: string;
  happened: string;
  means: string;
  fix: string;
  help_url: string;
}

/** How full the Google account is that holds the album, in bytes. For owners. */
export type Space =
  /** The album is not kept in Google Drive. */
  | { available: false }
  | {
      available: true;
      /** What the account's plan holds. */
      limit: number | null;
      /** By everything in the account, the trash included. */
      used: number;
      trash: number;
      /** The album's photos and videos. */
      album: number;
      /** So little is left that the owners are warned. */
      low: boolean;
    };

export type DirectReaders = 'off' | 'owners' | 'everyone';

/** Whose devices load encrypted files from Google Drive themselves. For owners. */
export type DirectReading =
  /** The server has no view-only account. */
  | { available: false }
  | {
      available: true;
      allowed_for: DirectReaders;
      /** False: photos or videos are left that are not encrypted, and until then nobody's do. */
      ready: boolean;
    };

/** Whether Google can look into the files. For owners. */
export type Encryption =
  /** The server has no key. */
  | { available: false }
  | {
      available: true;
      enabled: boolean;
      /** Older files are being brought in line with `enabled`. */
      converting: boolean;
      /** Tells which key it is, and opens nothing. */
      key: string;
      /** The owner put a new key in front of the old one. `done`: the old one can go. */
      key_change: 'running' | 'done' | null;
      total: number;
      encrypted: number;
      /** Photos and videos that are not in line with `enabled`. */
      left: number;
      trouble: 'space' | 'drive' | null;
    };

/** What a check of the encryption found so far. For owners. */
export interface EncryptionCheck {
  /** Every photo and video, not only a few. */
  everything: boolean;
  started_at: number;
  /** Null while it runs. */
  finished_at: number | null;
  /** Drive does not answer. It goes on later. */
  waiting: boolean;
  keys:
    | 'ok'
    | 'not_used'
    | 'missing'
    | 'does_not_open'
    | 'incomplete'
    | 'database_differs'
    | null;
  backup: 'ok' | 'missing' | 'old' | 'does_not_open' | 'damaged' | 'incomplete' | null;
  /** Like 2026-12-30. */
  backup_day: string | null;
  files: {
    total: number;
    left: number;
    /** The original, byte for byte. */
    same: number;
    /** Opens to its end, with nothing to compare it with. */
    opens: number;
    not_encrypted: number;
    /** Drive did not hand it over. */
    unread: number;
    bad: number;
    /** The first of them. */
    bad_files: Array<{
      moment_id: string;
      media_type: MediaType;
      captured_at: number;
      found: 'missing' | 'in_trash' | 'damaged' | 'other_key' | 'other_file' | 'differs';
    }>;
  };
}

export interface ShareResponse {
  token: string;
  url: string;
  expires_at: number;
}

export function mapMomentDto(dto: MomentDto): MomentItem {
  const capturedAt = dto.captured_at || dto.created_at;
  const dates = formatMomentDates(capturedAt);
  return {
    id: dto.id,
    ...dates,
    authorId: dto.author_id,
    authorName: dto.author_name,
    authorAvatar: dto.author_avatar,
    people: dto.people,
    type: dto.type,
    duration: formatDuration(dto.duration_sec),
    title: dto.title,
    caption: dto.caption,
    imageUrl: dto.has_preview ? dto.image_url : null,
    mediaUrl: fromDrive(dto.media_url),
    screenUrl: dto.screen_url ?? undefined,
    shareLink: `${window.location.origin}/?moment=${dto.id}`,
    capturedAt: capturedAt * 1000,
    createdAt: dto.created_at * 1000,
    dateKnown: dto.date_known,
    place:
      dto.place && dto.latitude != null && dto.longitude != null
        ? { name: dto.place, latitude: dto.latitude, longitude: dto.longitude }
        : undefined,
    camera: dto.camera ?? undefined,
  };
}

export function mapOnThisDayDto(dto: OnThisDayDto): OnThisDay {
  const [, month, day] = dto.day.split('-').map(Number);
  return {
    title: `あの日の思い出（${month}月${day}日）`,
    items: dto.years.flatMap(({ years_ago, moments }) =>
      moments.map((m) => ({ moment: mapMomentDto(m), yearsAgoLabel: `${years_ago}年前` })),
    ),
  };
}

export function mapMemberDto(dto: MemberDto): FamilyMember {
  return {
    id: dto.id,
    shortName: dto.short_name,
    avatar: dto.avatar,
    coverImage: dto.cover_image,
    albumLink: dto.album_link,
    photoCount: dto.photo_count,
    videoCount: dto.video_count,
    isOwner: dto.is_owner,
  };
}

function mapPeopleDto(dto: PeopleDto): People {
  const person = (p: PersonDto): Person => ({
    id: p.id,
    shortName: p.short_name,
    fullName: p.full_name,
    reading: p.reading,
    role: p.role,
    avatar: p.avatar,
    joined: p.joined,
    leavesTraces: p.leaves_traces,
    shareLinks: p.share_links,
  });
  return { members: dto.members.map(person), removed: dto.removed.map(person) };
}

export function mapFamily(dto: FamilyResponse): Family {
  return {
    name: dto.family_name,
    members: dto.members.map(mapMemberDto),
    momentCount: dto.moment_count,
    storesInDrive: dto.storage_backend === 'gdrive',
  };
}

function mapShareDto(dto: ShareDto): ShareLink {
  return {
    token: dto.token,
    albumName: dto.album_name ?? undefined,
    itemCount: dto.item_count,
    createdByName: dto.created_by_name,
    createdLabel: formatMomentDates(dto.created_at).fullDateLabel,
    endLabel: endLabel(dto.expires_at),
  };
}

export function mapReactionsDto(dto: ReactionsDto): Reactions {
  return {
    hearted: dto.hearted,
    heartNames: dto.heart_names,
    comments: dto.comments.map((c) => ({
      id: c.id,
      authorName: c.author_name,
      authorAvatar: c.author_avatar,
      body: c.body,
      timestampLabel: formatMomentDates(c.created_at).fullDateLabel,
      canDelete: c.can_delete,
    })),
  };
}

export function mapNotificationDto(dto: NotificationDto): NotificationItem {
  const dates = formatMomentDates(dto.created_at);
  return {
    id: dto.id,
    kind: dto.kind,
    momentId: dto.moment_id ?? undefined,
    authorName: dto.author_name,
    authorAvatar: dto.author_avatar,
    targetLabel: dto.target_label,
    mediaLabel: dto.media_label,
    timestampLabel: dates.fullDateLabel,
    thumbnailUrl: dto.thumbnail_url,
    comment: dto.comment ?? undefined,
    otherHearts: dto.other_hearts,
    unread: dto.unread,
    canDelete: dto.can_delete,
  };
}

export function mapSubscriberDto(dto: SubscriberDto): SubscriberDevice {
  return {
    id: dto.id,
    name: dto.name,
    roleLabel: dto.role_label,
    avatar: dto.avatar,
    enabled: dto.enabled,
    notifyLine: dto.notify_line,
    notifyNtfy: dto.notify_ntfy,
    notifyMemories: dto.notify_memories,
  };
}

/** `onProgress` gets the bytes sent so far; all of them means the file is being stored. */
export function uploadBlobWithProgress(
  target: UploadTarget,
  blob: Blob,
  contentType: string,
  onProgress?: (sentBytes: number) => void,
  options: { contentRange?: string; partial?: boolean; signal?: AbortSignal } = {},
): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    const viaServer = target.mode === 'proxy';
    xhr.open('PUT', viaServer ? apiUrl(target.upload_url) : target.upload_url, true);
    xhr.withCredentials = viaServer;
    xhr.setRequestHeader('Content-Type', target.content_type ?? contentType);
    if (options.contentRange) xhr.setRequestHeader('Content-Range', options.contentRange);

    let timer: ReturnType<typeof setTimeout> | undefined;
    const fail = (error: Error) => {
      clearTimeout(timer);
      reject(error);
    };
    const giveUpAfter = (ms: number, message: string) => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        fail(new Error(message));
        xhr.abort();
      }, ms);
    };
    const waitForBytes = () =>
      giveUpAfter(UPLOAD_STALL_MS, '送信が止まりました。通信状況を確認して、もう一度お試しください。');

    xhr.upload.onprogress = (ev) => {
      waitForBytes();
      onProgress?.(Math.min(ev.loaded, blob.size));
    };
    xhr.upload.onload = () => {
      giveUpAfter(UPLOAD_ANSWER_MS, '保存の確認ができませんでした。もう一度お試しください。');
      onProgress?.(blob.size);
    };
    xhr.onload = () => {
      // 308 is Drive's way to say that it waits for the next part.
      if ((xhr.status >= 200 && xhr.status < 300) || (options.partial && xhr.status === 308)) {
        clearTimeout(timer);
        resolve();
      } else {
        fail(new ApiError(xhr.status, errorText(xhr.status)));
      }
    };
    xhr.onerror = () =>
      fail(new Error('送信中に接続が切れました。通信状況を確認して、もう一度お試しください。'));
    options.signal?.addEventListener('abort', () => {
      fail(new Error('中止しました。'));
      xhr.abort();
    });
    waitForBytes();
    xhr.send(blob);
  });
}

export const api = {
  /** `share`: the share link to come back to. */
  lineLoginUrl: (share?: string) =>
    apiUrl(`/api/auth/line/start${share ? `?share=${encodeURIComponent(share)}` : ''}`),
  getMe: () => requestJson<AuthMeResponse>('/api/auth/me'),
  getJoinOptions: (invite_code: string) =>
    requestJson<{ family_name: string; is_new: boolean; members: JoinOption[] }>('/api/auth/join/options', {
      method: 'POST',
      body: JSON.stringify({ invite_code }),
    }),
  joinFamily: (invite_code: string, member_id: string) =>
    requestJson<{ ok: boolean; member_id: string }>('/api/auth/join', {
      method: 'POST',
      body: JSON.stringify({ invite_code, member_id }),
    }),
  /** Starts an album that nobody uses yet, as its first owner. */
  foundAlbum: (invite_code: string, short_name: string, full_name: string, reading: string) =>
    requestJson<{ ok: boolean; member_id: string }>('/api/auth/found', {
      method: 'POST',
      body: JSON.stringify({ invite_code, short_name, full_name, reading }),
    }),
  logout: () => requestJson<{ ok: boolean }>('/api/auth/logout', { method: 'POST' }),
  getFamily: () => requestJson<FamilyResponse>('/api/family'),
  // Each change answers with the family afterwards.
  getPeople: async () => mapPeopleDto(await requestJson<PeopleDto>('/api/family/people')),
  addPerson: async (input: PersonInput) =>
    mapPeopleDto(
      await requestJson<PeopleDto>('/api/family/people', {
        method: 'POST',
        body: JSON.stringify(input),
      }),
    ),
  updatePerson: async (id: MemberId, input: PersonInput) =>
    mapPeopleDto(
      await requestJson<PeopleDto>(`/api/family/people/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        body: JSON.stringify(input),
      }),
    ),
  removePerson: async (id: MemberId) =>
    mapPeopleDto(
      await requestJson<PeopleDto>(`/api/family/people/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      }),
    ),
  restorePerson: async (id: MemberId) =>
    mapPeopleDto(
      await requestJson<PeopleDto>(`/api/family/people/${encodeURIComponent(id)}/restore`, {
        method: 'POST',
      }),
    ),
  getMomentPage: async (
    query: MomentQuery,
    cursor: string | null,
    direction: Direction = 'older',
  ): Promise<MomentPage> => {
    const params = new URLSearchParams({ order: query.order });
    if (query.people.length > 0) params.set('person', query.people.join(','));
    if (query.type) params.set('type', query.type);
    if (query.text) params.set('text', query.text);
    if (cursor) params.set('cursor', cursor);
    else if (query.before !== undefined) params.set('before', String(query.before));
    if (direction === 'newer') params.set('direction', direction);
    const page = await requestJson<MomentPageDto>(`/api/moments?${params}`);
    return {
      moments: page.moments.map(mapMomentDto),
      nextCursor: page.next_cursor,
      newerCursor: page.newer_cursor,
      total: page.total ?? undefined,
      newer: page.newer ?? undefined,
    };
  },
  getMoment: async (id: string) =>
    mapMomentDto(await requestJson<MomentDto>(`/api/moments/${encodeURIComponent(id)}`)),
  getOnThisDay: async (day?: string) =>
    mapOnThisDayDto(
      await requestJson<OnThisDayDto>(
        `/api/on-this-day${day ? `?day=${encodeURIComponent(day)}` : ''}`,
      ),
    ),
  getSlideshow: async () =>
    (await requestJson<SlideshowItemDto[]>('/api/slideshow')).map((dto) =>
      mapSlideshowItem(dto, apiUrl, needsOriginal()),
    ),
  initUpload: (payload: {
    mime_type: string;
    thumb_mime_type?: string;
    media_type: MediaType;
    size_bytes: number;
    can_encrypt: boolean;
  }) =>
    requestJson<InitUploadResponse>('/api/uploads/init', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  findDuplicates: async (files: PickedFile[]) =>
    (
      await requestJson<{ files: DuplicateMatches[] }>('/api/uploads/duplicates', {
        method: 'POST',
        body: JSON.stringify({ files }),
      })
    ).files,
  resumeUpload: (uploadId: string) =>
    requestJson<ResumeUploadResponse>(`/api/uploads/${uploadId}/resume`, { method: 'POST' }),
  commitMoment: async (payload: {
    upload_id: string;
    duration_sec?: number;
    has_thumb: boolean;
    people: MemberId[];
    caption: string;
    captured_at?: number;
    /** Only the date of the file, which is good for sorting but is no memory. */
    date_is_guess?: boolean;
    notify_subscribers: boolean;
    /** Of a file that was encrypted: Drive does not know what is inside. */
    md5?: string;
  }) =>
    mapMomentDto(
      await requestJson<MomentDto>('/api/moments', {
        method: 'POST',
        body: JSON.stringify(payload),
      }),
    ),
  /** One notification for everything posted together. */
  announceMoments: (moment_ids: string[]) =>
    requestJson<{ ok: boolean; announced: boolean }>('/api/moments/announce', {
      method: 'POST',
      body: JSON.stringify({ moment_ids }),
    }),
  originalUrl: (id: string) => fromDrive(apiUrl(`/api/media/${id}?download=1`)),
  updateMoment: async (id: string, change: MomentChange) =>
    mapMomentDto(
      await requestJson<MomentDto>(`/api/moments/${id}`, {
        method: 'PATCH',
        body: JSON.stringify(change),
      }),
    ),
  /** For a video that was posted without one. */
  storePreview: async (id: string, preview: Blob) =>
    mapMomentDto(
      await requestJson<MomentDto>(`/api/moments/${id}/preview`, {
        method: 'PUT',
        headers: { 'Content-Type': preview.type },
        body: preview,
      }),
    ),
  /** A photo in the size of a screen. The first one that arrives is kept. */
  storeScreenCopy: (id: string, copy: Blob) =>
    requestJson<unknown>(`/api/moments/${id}/screen`, {
      method: 'PUT',
      headers: { 'Content-Type': copy.type },
      body: copy,
    }),
  deleteMoment: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/moments/${id}`, { method: 'DELETE' }),
  getAlbumDeletion: (memberId: MemberId) =>
    requestJson<AlbumDeletionPreview>(`/api/albums/${memberId}/deletion`),
  deleteAlbum: (memberId: MemberId, version: string) =>
    requestJson<{ ok: boolean }>(
      `/api/albums/${memberId}?version=${encodeURIComponent(version)}`,
      { method: 'DELETE' },
    ),
  getReactions: async (momentIds: string[]) => {
    const query = encodeURIComponent(momentIds.join(','));
    const loaded = await requestJson<Record<string, ReactionsDto>>(`/api/reactions?moments=${query}`);
    return Object.fromEntries(
      Object.entries(loaded).map(([id, dto]) => [id, mapReactionsDto(dto)]),
    );
  },
  setHeart: async (momentId: string, on: boolean) =>
    mapReactionsDto(
      await requestJson<ReactionsDto>(`/api/moments/${momentId}/heart`, {
        method: on ? 'PUT' : 'DELETE',
      }),
    ),
  addComment: async (momentId: string, body: string) =>
    mapReactionsDto(
      await requestJson<ReactionsDto>(`/api/moments/${momentId}/comments`, {
        method: 'POST',
        body: JSON.stringify({ body }),
      }),
    ),
  deleteComment: async (commentId: string) =>
    mapReactionsDto(
      await requestJson<ReactionsDto>(`/api/comments/${commentId}`, { method: 'DELETE' }),
    ),
  toggleAlbumSubscription: (memberId: MemberId, enabled: boolean) =>
    requestJson<{ ok: boolean; enabled: boolean }>(`/api/albums/${memberId}/subscription`, {
      method: 'PATCH',
      body: JSON.stringify({ enabled }),
    }),
  getEncryption: () => requestJson<Encryption>('/api/encryption'),
  updateEncryption: (change: { enabled?: boolean; converting?: boolean }) =>
    requestJson<Encryption>('/api/encryption', { method: 'PATCH', body: JSON.stringify(change) }),
  getDirectReading: () => requestJson<DirectReading>('/api/direct-reading'),
  updateDirectReading: (allowed_for: DirectReaders) =>
    requestJson<DirectReading>('/api/direct-reading', {
      method: 'PATCH',
      body: JSON.stringify({ allowed_for }),
    }),
  getSpace: () => requestJson<Space>('/api/space'),
  getEncryptionCheck: () => requestJson<EncryptionCheck | null>('/api/encryption/check'),
  startEncryptionCheck: (everything: boolean) =>
    requestJson<EncryptionCheck | null>('/api/encryption/check', {
      method: 'POST',
      body: JSON.stringify({ everything }),
    }),
  stopEncryptionCheck: () =>
    requestJson<EncryptionCheck | null>('/api/encryption/check', { method: 'DELETE' }),
  getProblems: () => requestJson<Problem[]>('/api/problems'),
  getNotifications: async () =>
    (await requestJson<NotificationDto[]>('/api/notifications')).map(mapNotificationDto),
  markAllNotificationsRead: () =>
    requestJson<{ ok: boolean }>('/api/notifications/read-all', { method: 'POST' }),
  markNotificationRead: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/notifications/${id}/read`, { method: 'POST' }),
  deleteNotification: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/notifications/${id}`, { method: 'DELETE' }),
  getSubscribers: async () =>
    (await requestJson<SubscriberDto[]>('/api/subscribers')).map(mapSubscriberDto),
  updateSubscriber: (
    memberId: string,
    patch: {
      enabled?: boolean;
      notify_line?: boolean;
      notify_ntfy?: boolean;
      notify_memories?: boolean;
    },
  ) =>
    requestJson<{ ok: boolean }>(`/api/subscribers/${memberId}`, {
      method: 'PATCH',
      body: JSON.stringify(patch),
    }),
  getShared: (token: string) =>
    requestJson<SharedMoments>(`/api/s/${encodeURIComponent(token)}`),
  getShares: async () => (await requestJson<ShareDto[]>('/api/shares')).map(mapShareDto),
  deleteShare: (token: string) =>
    requestJson<{ ok: boolean }>(`/api/shares/${encodeURIComponent(token)}`, {
      method: 'DELETE',
    }),
  createShare: (payload: { scope: 'album' | 'moment' | 'bundle'; target_ids: string[] }) =>
    requestJson<ShareResponse>('/api/shares', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
};
