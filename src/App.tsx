import { useEffect, useMemo, useState } from 'react';
import { AppShell } from './components/AppShell';
import { Icon } from './components/Icon';
import { LoginScreen } from './components/LoginScreen';
import { MediaLightboxModal } from './components/MediaLightboxModal';
import { MemberAlbumsScreen } from './components/MemberAlbumsScreen';
import { NotificationsScreen } from './components/NotificationsScreen';
import { ShareSheetModal } from './components/ShareSheetModal';
import { TimelineFilterStrip, TimelineScreen } from './components/TimelineScreen';
import { UploadMediaScreen } from './components/UploadMediaScreen';
import {
  FAMILY_NAME,
  INITIAL_MOMENTS,
  INITIAL_NOTIFICATIONS,
  INITIAL_SUBSCRIBERS,
  MEMBER_MAP,
} from './data/keepsakeData';
import type {
  FamilyMember,
  LightboxPayload,
  MediaType,
  MemberId,
  MomentItem,
  NotificationItem,
  ScreenId,
  ShareSheetPayload,
  SubscriberDevice,
  ToastBanner,
} from './types';

const STORAGE_KEY = 'keepsake_chen_family_state_v1';

interface PersistedState {
  currentUserId: Exclude<MemberId, 'milo'>;
  moments: MomentItem[];
  notifications: NotificationItem[];
  subscribers: SubscriberDevice[];
  subscribedAlbumIds: MemberId[];
}

function loadPersistedState(): Partial<PersistedState> | null {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<PersistedState>;
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}

export default function App() {
  const saved = useMemo(() => loadPersistedState(), []);

  const [screen, setScreen] = useState<ScreenId>('timeline');
  const [currentUserId, setCurrentUserId] = useState<Exclude<MemberId, 'milo'>>(
    saved?.currentUserId && ['maya', 'leo', 'lin'].includes(saved.currentUserId)
      ? saved.currentUserId
      : 'maya',
  );
  const [moments, setMoments] = useState<MomentItem[]>(
    Array.isArray(saved?.moments) && saved.moments.length > 0
      ? saved.moments
      : INITIAL_MOMENTS,
  );
  const [notifications, setNotifications] = useState<NotificationItem[]>(
    Array.isArray(saved?.notifications) && saved.notifications.length > 0
      ? saved.notifications
      : INITIAL_NOTIFICATIONS,
  );
  const [subscribers, setSubscribers] = useState<SubscriberDevice[]>(
    Array.isArray(saved?.subscribers) && saved.subscribers.length > 0
      ? saved.subscribers
      : INITIAL_SUBSCRIBERS,
  );
  const [subscribedAlbumIds, setSubscribedAlbumIds] = useState<MemberId[]>(
    Array.isArray(saved?.subscribedAlbumIds)
      ? saved.subscribedAlbumIds
      : ['milo', 'maya', 'leo', 'lin'],
  );

  const [selectedPeopleFilter, setSelectedPeopleFilter] = useState<MemberId[]>([]);
  const [activeAlbumMemberId, setActiveAlbumMemberId] = useState<MemberId | null>(null);
  const [toastBanner, setToastBanner] = useState<ToastBanner | null>({
    title: 'レオがミロの動画を追加しました',
    subtitle: '登録済みの家族4人に通知を送信しました',
  });
  const [sharePayload, setSharePayload] = useState<ShareSheetPayload | null>(null);
  const [lightboxPayload, setLightboxPayload] = useState<LightboxPayload | null>(null);

  useEffect(() => {
    try {
      const payload: PersistedState = {
        currentUserId,
        // Avoid blowing localStorage quota with very large inline video data URLs
        moments: moments.filter((m) => !m.imageUrl.startsWith('data:video/')),
        notifications,
        subscribers,
        subscribedAlbumIds,
      };
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // Ignore storage quota errors gracefully
    }
  }, [currentUserId, moments, notifications, subscribers, subscribedAlbumIds]);

  const currentUser = MEMBER_MAP[currentUserId];
  const unreadCount = notifications.filter((n) => n.unread).length;
  const activeSubscriberCount = subscribers.filter((s) => s.enabled).length;

  const handleTogglePersonFilter = (person: MemberId | 'all') => {
    if (person === 'all') {
      setSelectedPeopleFilter([]);
      return;
    }
    setSelectedPeopleFilter((prev) =>
      prev.includes(person) ? prev.filter((id) => id !== person) : [...prev, person],
    );
  };

  const handleOpenMemberAlbum = (memberId: MemberId) => {
    setActiveAlbumMemberId(memberId);
    setScreen('albums');
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const handleToggleAlbumSubscription = (memberId: MemberId) => {
    setSubscribedAlbumIds((prev) =>
      prev.includes(memberId)
        ? prev.filter((id) => id !== memberId)
        : [...prev, memberId],
    );
  };

  const handleShareAlbum = (member: FamilyMember) => {
    setSharePayload({
      mode: 'album',
      title: `${member.fullName} のアルバムを共有`,
      subtitle: 'リンクのみ — 受け取った人はこのアルバムの更新を閲覧できます。',
      link: member.albumLink,
      confirmLabel: 'アルバムリンクを共有',
      confirmDoneText: 'アルバムリンクの共有準備ができました。',
      thumbnails: [],
    });
  };

  const handleShareMoments = (items: MomentItem[]) => {
    if (items.length === 0) return;
    const count = items.length;
    setSharePayload({
      mode: 'media',
      title: count === 1 ? '写真を1枚共有' : `写真を${count}枚共有`,
      subtitle:
        count === 1
          ? '共有リンクと写真ファイルが含まれます。'
          : `共有リンクと${count}枚の写真ファイル（1〜5枚）が含まれます。`,
      link:
        count === 1
          ? items[0].shareLink
          : `https://omohide.family/chen/bundle-${count}`,
      confirmLabel:
        count === 1
          ? 'リンクと写真を共有'
          : `リンクと${count}枚の写真を共有`,
      confirmDoneText:
        count === 1
          ? 'リンクと写真ファイルの共有準備ができました。'
          : `リンクと${count}枚の写真ファイルの共有準備ができました。`,
      thumbnails: items.map((item) => ({
        url: item.imageUrl,
        alt: item.title,
        type: item.type,
      })),
    });
  };

  const handleOpenLightbox = (
    items: MomentItem[],
    index: number,
    titleOverride?: string,
  ) => {
    setLightboxPayload({ items, index, titleOverride });
  };

  const handlePostMoment = (payload: {
    imageUrl: string;
    type: MediaType;
    duration?: string;
    people: MemberId[];
    caption: string;
    notifySubscribers: boolean;
  }) => {
    const now = new Date();
    const hours = String(now.getHours()).padStart(2, '0');
    const mins = String(now.getMinutes()).padStart(2, '0');
    const timeStr = `${hours}:${mins}`;
    const newId = `m-${Date.now()}`;
    const targetNames = payload.people.map((id) => MEMBER_MAP[id].shortName).join('と');

    const newMoment: MomentItem = {
      id: newId,
      dayGroup: '今日',
      daySubtitle: '12月28日',
      time: timeStr,
      fullDateLabel: `今日 · ${timeStr}`,
      shortDate: '12月28日',
      authorId: currentUserId,
      authorName: currentUser.fullName,
      authorAvatar: currentUser.avatar,
      people: payload.people,
      type: payload.type,
      duration: payload.type === 'video' ? (payload.duration ?? '0:18') : undefined,
      title: payload.caption.slice(0, 18) || '新しい思い出',
      caption: payload.caption,
      imageUrl: payload.imageUrl,
      shareLink: `https://omohide.family/chen/m/${newId}`,
      createdAt: Date.now(),
    };

    setMoments((prev) => [newMoment, ...prev]);

    if (payload.notifySubscribers) {
      const newNotif: NotificationItem = {
        id: `n-${Date.now()}`,
        momentId: newId,
        authorName: currentUser.fullName,
        authorAvatar: currentUser.avatar,
        targetLabel: targetNames,
        mediaLabel: payload.type === 'video' ? `動画（${newMoment.duration}）` : '写真',
        timestampLabel: `今日 · ${timeStr}`,
        thumbnailUrl: payload.imageUrl,
        unread: true,
      };
      setNotifications((prev) => [newNotif, ...prev]);
      setToastBanner({
        title: `${currentUser.shortName}が${targetNames}の${
          payload.type === 'video' ? '動画' : '写真'
        }を追加しました`,
        subtitle: `登録済みの家族${activeSubscriberCount}人に通知を送信しました`,
      });
    }
  };

  const handleMarkAllRead = () => {
    setNotifications((prev) => prev.map((n) => ({ ...n, unread: false })));
  };

  const handleOpenNotification = (notif: NotificationItem) => {
    setNotifications((prev) =>
      prev.map((n) => (n.id === notif.id ? { ...n, unread: false } : n)),
    );
    setSelectedPeopleFilter([]);
    setScreen('timeline');
    if (notif.momentId) {
      const idx = moments.findIndex((m) => m.id === notif.momentId);
      if (idx >= 0) {
        setLightboxPayload({ items: moments, index: idx });
      }
    }
  };

  const handleToggleSubscriber = (subscriberId: string) => {
    setSubscribers((prev) =>
      prev.map((sub) =>
        sub.id === subscriberId ? { ...sub, enabled: !sub.enabled } : sub,
      ),
    );
  };

  const handleNavigate = (nextScreen: ScreenId) => {
    if (nextScreen === 'albums' && screen === 'albums') {
      setActiveAlbumMemberId(null);
    }
    setScreen(nextScreen);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const handleLogin = (memberId: Exclude<MemberId, 'milo'>) => {
    setCurrentUserId(memberId);
    setScreen('timeline');
    window.scrollTo({ top: 0 });
  };

  if (screen === 'login') {
    return <LoginScreen onLogin={handleLogin} />;
  }

  const mobileNotificationsHeader = (
    <header className="bg-light-surface border-b border-light-outline-variant px-page-margin pt-gutter-lg pb-gutter-md flex items-center justify-between gap-gutter-sm">
      <div className="flex items-center gap-gutter-sm">
        <button
          type="button"
          onClick={() => handleNavigate('timeline')}
          aria-label="タイムラインに戻る"
          className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant hover:bg-light-surface-container-low transition-colors"
        >
          <Icon name="arrow_back" size={20} />
        </button>
        <h1 className="font-headline text-headline-lg-mobile text-light-on-surface">
          通知
        </h1>
      </div>

      <span className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant whitespace-nowrap">
        <Icon name="family_restroom" size={16} className="text-light-primary" />
        <span className="font-label text-label-md">{FAMILY_NAME}</span>
      </span>
    </header>
  );

  return (
    <>
      <AppShell
        activeScreen={screen}
        currentUser={currentUser}
        unreadCount={unreadCount}
        activeSubscriberCount={activeSubscriberCount}
        onNavigate={handleNavigate}
        onLogout={() => setScreen('login')}
        mobileHeaderOverride={
          screen === 'notifications' ? mobileNotificationsHeader : undefined
        }
        headerExtras={
          screen === 'timeline' ? (
            <TimelineFilterStrip
              selectedPeople={selectedPeopleFilter}
              onTogglePerson={handleTogglePersonFilter}
            />
          ) : undefined
        }
      >
        {screen === 'timeline' && (
          <TimelineScreen
            moments={moments}
            selectedPeople={selectedPeopleFilter}
            onClearPeopleFilter={() => setSelectedPeopleFilter([])}
            toastBanner={toastBanner}
            onDismissToast={() => setToastBanner(null)}
            onOpenMemberAlbum={handleOpenMemberAlbum}
            onOpenLightbox={handleOpenLightbox}
            onShareMoments={handleShareMoments}
          />
        )}

        {screen === 'albums' && (
          <MemberAlbumsScreen
            moments={moments}
            activeMemberId={activeAlbumMemberId}
            subscribedAlbumIds={subscribedAlbumIds}
            onSelectMember={setActiveAlbumMemberId}
            onToggleAlbumSubscription={handleToggleAlbumSubscription}
            onShareAlbum={handleShareAlbum}
            onShareMoments={handleShareMoments}
            onOpenLightbox={handleOpenLightbox}
          />
        )}

        {screen === 'upload' && (
          <UploadMediaScreen
            activeSubscriberCount={activeSubscriberCount}
            onPostMoment={handlePostMoment}
            onViewTimeline={() => {
              setSelectedPeopleFilter([]);
              handleNavigate('timeline');
            }}
          />
        )}

        {screen === 'notifications' && (
          <NotificationsScreen
            currentUser={currentUser}
            notifications={notifications}
            subscribers={subscribers}
            onMarkAllRead={handleMarkAllRead}
            onOpenNotification={handleOpenNotification}
            onToggleSubscriber={handleToggleSubscriber}
            onLogout={() => setScreen('login')}
          />
        )}
      </AppShell>

      <ShareSheetModal
        payload={sharePayload}
        onClose={() => setSharePayload(null)}
      />

      <MediaLightboxModal
        payload={lightboxPayload}
        onClose={() => setLightboxPayload(null)}
        onIndexChange={(nextIndex) =>
          setLightboxPayload((prev) =>
            prev ? { ...prev, index: nextIndex } : null,
          )
        }
        onShareMoment={(moment) => handleShareMoments([moment])}
      />
    </>
  );
}
