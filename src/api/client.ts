import type {
  Family,
  FamilyMember,
  JoinOption,
  MediaType,
  MemberId,
  MomentItem,
  NotificationItem,
  SubscriberDevice,
} from '../types';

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

async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(apiUrl(path), {
    ...init,
    credentials: 'include',
    headers: {
      ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  });
  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) message = data.error;
    } catch {
      // Ignore JSON parse errors on non-JSON responses
    }
    throw new ApiError(res.status, message);
  }
  return (await res.json()) as T;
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
}

export interface FamilyResponse {
  family_name: string;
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
  media_url: string;
  captured_at: number;
  created_at: number;
}

interface NotificationDto {
  id: string;
  moment_id?: string | null;
  author_name: string;
  author_avatar: string;
  target_label: string;
  media_label: string;
  thumbnail_url: string;
  unread: boolean;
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
}

export interface UploadTarget {
  mode: 'proxy' | 'presigned_put';
  upload_url: string;
  content_type?: string;
}

export interface InitUploadResponse {
  upload_id: string;
  backend: string;
  media: UploadTarget;
  thumb: UploadTarget | null;
}

export interface ShareResponse {
  token: string;
  url: string;
  expires_at: number | null;
}

function formatDuration(sec?: number | null): string | undefined {
  if (sec == null || !Number.isFinite(sec)) return undefined;
  const safe = Math.max(0, Math.floor(sec));
  const mins = Math.floor(safe / 60);
  const rem = safe % 60;
  return `${mins}:${rem < 10 ? '0' : ''}${rem}`;
}

function formatMomentDates(unixSec: number) {
  const date = new Date(unixSec * 1000);
  const now = new Date();
  const isToday = date.toDateString() === now.toDateString();
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday = date.toDateString() === yesterday.toDateString();

  const month = date.getMonth() + 1;
  const day = date.getDate();
  const shortDate = `${month}月${day}日`;
  const hours = String(date.getHours()).padStart(2, '0');
  const mins = String(date.getMinutes()).padStart(2, '0');
  const time = `${hours}:${mins}`;
  const dayGroup = isToday ? '今日' : isYesterday ? '昨日' : shortDate;
  return { dayGroup, daySubtitle: shortDate, time, shortDate, fullDateLabel: `${dayGroup} · ${time}` };
}

export function mapMomentDto(dto: MomentDto): MomentItem {
  const dates = formatMomentDates(dto.captured_at || dto.created_at);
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
    imageUrl: dto.image_url,
    mediaUrl: dto.media_url,
    shareLink: `${window.location.origin}/?moment=${dto.id}`,
    createdAt: dto.created_at * 1000,
  };
}

export function mapMemberDto(dto: MemberDto): FamilyMember {
  return {
    id: dto.id,
    shortName: dto.short_name,
    fullName: dto.full_name,
    avatar: dto.avatar,
    coverImage: dto.cover_image,
    albumLink: dto.album_link,
    photoCount: dto.photo_count,
    videoCount: dto.video_count,
  };
}

export function mapFamily(dto: FamilyResponse): Family {
  return {
    name: dto.family_name,
    members: dto.members.map(mapMemberDto),
    momentCount: dto.moment_count,
  };
}

export function mapNotificationDto(dto: NotificationDto): NotificationItem {
  const dates = formatMomentDates(dto.created_at);
  return {
    id: dto.id,
    momentId: dto.moment_id ?? undefined,
    authorName: dto.author_name,
    authorAvatar: dto.author_avatar,
    targetLabel: dto.target_label,
    mediaLabel: dto.media_label,
    timestampLabel: dates.fullDateLabel,
    thumbnailUrl: dto.thumbnail_url,
    unread: dto.unread,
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
  };
}

export function uploadBlobWithProgress(
  target: UploadTarget,
  blob: Blob,
  contentType: string,
  onProgress?: (pct: number) => void,
): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    const url = target.mode === 'proxy' ? apiUrl(target.upload_url) : target.upload_url;
    xhr.open('PUT', url, true);
    if (target.mode === 'proxy') {
      xhr.withCredentials = true;
    }
    xhr.setRequestHeader('Content-Type', target.content_type ?? contentType);
    xhr.upload.onprogress = (ev) => {
      if (ev.lengthComputable && onProgress) {
        onProgress(Math.round((ev.loaded / ev.total) * 100));
      }
    };
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) {
        resolve();
      } else {
        reject(new ApiError(xhr.status, `Upload failed (${xhr.status})`));
      }
    };
    xhr.onerror = () => reject(new Error('Network error during upload'));
    xhr.send(blob);
  });
}

export const api = {
  lineLoginUrl: () => apiUrl('/api/auth/line/start'),
  getMe: () => requestJson<AuthMeResponse>('/api/auth/me'),
  getJoinOptions: (invite_code: string) =>
    requestJson<{ family_name: string; members: JoinOption[] }>('/api/auth/join/options', {
      method: 'POST',
      body: JSON.stringify({ invite_code }),
    }),
  joinFamily: (invite_code: string, member_id: string) =>
    requestJson<{ ok: boolean; member_id: string }>('/api/auth/join', {
      method: 'POST',
      body: JSON.stringify({ invite_code, member_id }),
    }),
  logout: () => requestJson<{ ok: boolean }>('/api/auth/logout', { method: 'POST' }),
  getFamily: () => requestJson<FamilyResponse>('/api/family'),
  getMoments: async () => (await requestJson<MomentDto[]>('/api/moments')).map(mapMomentDto),
  initUpload: (payload: {
    mime_type: string;
    thumb_mime_type?: string;
    media_type: MediaType;
    size_bytes: number;
  }) =>
    requestJson<InitUploadResponse>('/api/uploads/init', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  commitMoment: async (payload: {
    upload_id: string;
    duration_sec?: number;
    people: MemberId[];
    caption: string;
    notify_subscribers: boolean;
  }) =>
    mapMomentDto(
      await requestJson<MomentDto>('/api/moments', {
        method: 'POST',
        body: JSON.stringify(payload),
      }),
    ),
  toggleAlbumSubscription: (memberId: MemberId, enabled: boolean) =>
    requestJson<{ ok: boolean; enabled: boolean }>(`/api/albums/${memberId}/subscription`, {
      method: 'PATCH',
      body: JSON.stringify({ enabled }),
    }),
  getNotifications: async () =>
    (await requestJson<NotificationDto[]>('/api/notifications')).map(mapNotificationDto),
  markAllNotificationsRead: () =>
    requestJson<{ ok: boolean }>('/api/notifications/read-all', { method: 'POST' }),
  markNotificationRead: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/notifications/${id}/read`, { method: 'POST' }),
  getSubscribers: async () =>
    (await requestJson<SubscriberDto[]>('/api/subscribers')).map(mapSubscriberDto),
  updateSubscriber: (
    memberId: string,
    patch: { enabled?: boolean; notify_line?: boolean; notify_ntfy?: boolean },
  ) =>
    requestJson<{ ok: boolean; enabled: boolean; notify_line: boolean; notify_ntfy: boolean }>(
      `/api/subscribers/${memberId}`,
      {
        method: 'PATCH',
        body: JSON.stringify(patch),
      },
    ),
  createShare: (payload: { scope: 'album' | 'moment' | 'bundle'; target_ids: string[] }) =>
    requestJson<ShareResponse>('/api/shares', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
};
