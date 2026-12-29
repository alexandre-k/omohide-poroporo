import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  ApiError,
  api,
  mapFamily,
  type MomentChange,
  type NotificationChannels,
} from './api/client';
import { AppShell } from './components/AppShell';
import { ConfirmDeleteModal } from './components/ConfirmDeleteModal';
import { EditMomentModal } from './components/EditMomentModal';
import { Icon } from './components/Icon';
import { LoginScreen } from './components/LoginScreen';
import { MediaLightboxModal } from './components/MediaLightboxModal';
import { MemberAlbumsScreen } from './components/MemberAlbumsScreen';
import { NotificationsScreen } from './components/NotificationsScreen';
import { SaveOriginalModal } from './components/SaveOriginalModal';
import { ShareSheetModal } from './components/ShareSheetModal';
import { OnThisDaySection } from './components/OnThisDaySection';
import { TimelineFilterStrip, TimelineScreen } from './components/TimelineScreen';
import { UploadMediaScreen } from './components/UploadMediaScreen';
import { albumDeletion, momentsDeletion } from './deletion';
import { FamilyProvider } from './family';
import { NotifyInvitation, NotifySetting } from './notify/NotifyCards';
import { NotifyGuide } from './notify/NotifyGuide';
import { useFreshAlbum } from './notify/useFreshAlbum';
import { useNotify } from './notify/useNotify';
import { countLabel, notificationLabel } from './upload/labels';
import type { BatchResult } from './upload/queue';
import { useUploadQueue } from './upload/useUploadQueue';
import type {
  DeleteRequest,
  Family,
  FamilyMember,
  LightboxPayload,
  MemberId,
  MomentItem,
  NotificationItem,
  ScreenId,
  ShareSheetPayload,
  SubscriberDevice,
  ToastBanner,
} from './types';
import { MomentPager, neighbour, type MomentOrder } from './utils/momentPages';
import { download, needsShareSheet } from './utils/saveOriginal';

export default function App() {
  const [authLoading, setAuthLoading] = useState(true);
  const [authenticated, setAuthenticated] = useState(false);
  const [needsOnboarding, setNeedsOnboarding] = useState(false);
  const [lineDisplayName, setLineDisplayName] = useState<string | undefined>();
  const [authError, setAuthError] = useState<string | null>(null);
  const [channels, setChannels] = useState<NotificationChannels>({
    line_messaging: false,
    ntfy: false,
  });

  const [screen, setScreen] = useState<ScreenId>('timeline');
  const [currentUserId, setCurrentUserId] = useState<MemberId | null>(null);
  const [isOwner, setIsOwner] = useState(false);
  const [family, setFamily] = useState<Family | null>(null);
  const [timelinePager] = useState(() => new MomentPager(api.getMomentPage));
  const [albumPager] = useState(() => new MomentPager(api.getMomentPage));
  const [timelineOrder, setTimelineOrder] = useState<MomentOrder>('captured');
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);
  const [subscribers, setSubscribers] = useState<SubscriberDevice[]>([]);
  const [subscribedAlbumIds, setSubscribedAlbumIds] = useState<MemberId[]>([]);

  const [selectedPeopleFilter, setSelectedPeopleFilter] = useState<MemberId[]>([]);
  const [activeAlbumMemberId, setActiveAlbumMemberId] = useState<MemberId | null>(null);
  const [toastBanner, setToastBanner] = useState<ToastBanner | null>(null);
  const [sharePayload, setSharePayload] = useState<ShareSheetPayload | null>(null);
  const [lightboxPayload, setLightboxPayload] = useState<LightboxPayload | null>(null);
  const [editing, setEditing] = useState<MomentItem | null>(null);
  const [saving, setSaving] = useState<MomentItem | null>(null);
  const [deleteRequest, setDeleteRequest] = useState<DeleteRequest | null>(null);
  // The photos from past years load on their own, so an edit or a delete has them load again.
  const [memoriesVersion, setMemoriesVersion] = useState(0);

  // Lives here and not in the upload screen, so that it goes on while other screens are open.
  const uploadQueue = useUploadQueue();

  const notify = useNotify(authenticated ? currentUserId : null);
  useFreshAlbum(
    useCallback(() => uploadQueue.getState().items.length > 0, [uploadQueue]),
  );

  const loadAppData = useCallback(async () => {
    const [loadedFamily, loadedNotifs, loadedSubs] = await Promise.all([
      api.getFamily(),
      api.getNotifications(),
      api.getSubscribers(),
    ]);
    setNotifications(loadedNotifs);
    setSubscribers(loadedSubs);
    setFamily(mapFamily(loadedFamily));
    setSubscribedAlbumIds(
      loadedFamily.members.filter((m) => m.subscribed).map((m) => m.id),
    );
  }, []);

  /** Shows one post, wherever it is in the album, over the posts that were added around it. */
  const openMoment = useCallback(
    async (id: string, showComments = false) => {
      setSelectedPeopleFilter([]);
      setTimelineOrder('posted');
      setScreen('timeline');
      try {
        setLightboxPayload({
          moment: await api.getMoment(id),
          pager: timelinePager,
          showComments,
        });
      } catch (err) {
        setToastBanner(
          err instanceof ApiError && err.status === 404
            ? { title: 'この思い出は見つかりませんでした', subtitle: '削除された可能性があります。' }
            : { title: '思い出を開けませんでした', subtitle: 'もう一度お試しください。' },
        );
      }
    },
    [timelinePager],
  );

  const bootstrap = useCallback(async () => {
    setAuthLoading(true);
    const params = new URLSearchParams(window.location.search);
    const errParam = params.get('auth_error');
    if (errParam) {
      // LINE's own words are English and technical.
      setAuthError('LINEでのログインが完了しませんでした。もう一度お試しください。');
    }

    try {
      const me = await api.getMe();
      setChannels(me.notifications);
      if (me.authenticated && me.member && !me.needs_onboarding) {
        setNeedsOnboarding(false);
        setCurrentUserId(me.member.id);
        setIsOwner(me.member.role === 'owner');
        await loadAppData();
        setAuthenticated(true);
        setScreen('timeline');
        void uploadQueue.announceLeftOver();
        // The link in a LINE notification.
        const momentId = params.get('moment');
        if (momentId) {
          window.history.replaceState({}, '', '/');
          void openMoment(momentId);
        }
      } else if (me.authenticated && me.needs_onboarding) {
        setAuthenticated(false);
        setNeedsOnboarding(true);
        setLineDisplayName(me.line_profile?.display_name);
      } else {
        setAuthenticated(false);
        setNeedsOnboarding(false);
      }
    } catch (err) {
      setAuthenticated(false);
      setAuthError(err instanceof Error ? err.message : 'サーバーに接続できませんでした。');
    } finally {
      setAuthLoading(false);
    }
  }, [loadAppData, openMoment, uploadQueue]);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  const me = useMemo(() => ({ id: currentUserId ?? '', isOwner }), [currentUserId, isOwner]);
  const currentUser = family?.members.find((m) => m.id === currentUserId);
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

  const handleToggleAlbumSubscription = async (memberId: MemberId) => {
    const nextEnabled = !subscribedAlbumIds.includes(memberId);
    setSubscribedAlbumIds((prev) =>
      nextEnabled ? [...prev, memberId] : prev.filter((id) => id !== memberId),
    );
    try {
      await api.toggleAlbumSubscription(memberId, nextEnabled);
    } catch {
      // Revert on failure
      setSubscribedAlbumIds((prev) =>
        nextEnabled ? prev.filter((id) => id !== memberId) : [...prev, memberId],
      );
    }
  };

  const handleShareAlbum = async (member: FamilyMember) => {
    let link = member.albumLink;
    try {
      const created = await api.createShare({ scope: 'album', target_ids: [member.id] });
      link = created.url;
    } catch {
      // Fallback to canonical album link if share creation fails
    }
    setSharePayload({
      mode: 'album',
      title: `${member.fullName} のアルバムを共有`,
      subtitle: 'リンクのみ — 受け取った人はこのアルバムの更新を閲覧できます。',
      link,
      confirmLabel: 'アルバムリンクを共有',
      confirmDoneText: 'アルバムリンクの共有準備ができました。',
      thumbnails: [],
    });
  };

  const handleShareMoments = async (items: MomentItem[]) => {
    if (items.length === 0) return;
    const count = items.length;
    let link = items[0].shareLink;
    try {
      const created = await api.createShare({
        scope: count === 1 ? 'moment' : 'bundle',
        target_ids: items.map((i) => i.id),
      });
      link = created.url;
    } catch {
      // Fallback to existing share link
    }
    setSharePayload({
      mode: 'media',
      title: count === 1 ? '写真を1枚共有' : `写真を${count}枚共有`,
      subtitle:
        count === 1
          ? '共有リンクと写真ファイルが含まれます。'
          : `共有リンクと${count}枚の写真ファイル（1〜5枚）が含まれます。`,
      link,
      confirmLabel:
        count === 1 ? 'リンクと写真を共有' : `リンクと${count}枚の写真を共有`,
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

  const handleMomentCreated = () => {
    // The post may belong anywhere in the lists, so they start over when they are next opened.
    timelinePager.markStale();
    albumPager.markStale();
  };

  const handleBatchPosted = (batch: BatchResult) => {
    void api
      .getFamily()
      .then((loaded) => setFamily(mapFamily(loaded)))
      .catch(() => undefined);
    void api.getNotifications().then(setNotifications).catch(() => undefined);
    setToastBanner({
      title: `${currentUser?.shortName ?? ''}が${countLabel(batch.photos, batch.videos)}を追加しました`,
      subtitle: notificationLabel(batch, activeSubscriberCount),
    });
  };
  uploadQueue.onPosted = handleMomentCreated;
  uploadQueue.onFinished = handleBatchPosted;

  const refreshCounts = () => {
    void api
      .getFamily()
      .then((loaded) => setFamily(mapFamily(loaded)))
      .catch(() => undefined);
  };

  const handleSaveOriginal = (moment: MomentItem) => {
    if (needsShareSheet()) setSaving(moment);
    else download(moment);
  };

  const handleSaveMoment = async (moment: MomentItem, change: MomentChange) => {
    const saved = await api.updateMoment(moment.id, change);
    for (const pager of [timelinePager, albumPager, lightboxPayload?.pager]) pager?.replace(saved);
    setLightboxPayload((prev) => prev && { ...prev, moment: saved });
    if (change.people || change.captured_at !== undefined) {
      // It may belong in a list, or a part of one, that is not here.
      timelinePager.markStale();
      albumPager.markStale();
    }
    setMemoriesVersion((v) => v + 1);
    if (change.people) {
      refreshCounts();
      void api.getNotifications().then(setNotifications).catch(() => undefined);
    }
  };

  const handleMomentDeleted = (id: string) => {
    // The full-screen view goes on with the photo next to the deleted one.
    if (lightboxPayload?.moment.id === id) {
      const { pager } = lightboxPayload;
      const next = neighbour(pager.getState(), id, 1) ?? neighbour(pager.getState(), id, -1);
      setLightboxPayload(next && { ...lightboxPayload, moment: next, showComments: false });
      pager.remove(id);
    }
    timelinePager.remove(id);
    albumPager.remove(id);
    setNotifications((prev) => prev.filter((n) => n.momentId !== id));
    setMemoriesVersion((v) => v + 1);
    refreshCounts();
  };

  const handleRequestDeleteMoments = (items: MomentItem[]) => {
    if (!family) return;
    const mine = items.filter((m) => isOwner || m.authorId === currentUserId);
    if (mine.length === 0) return;
    const albumNames = family.members
      .filter((member) => mine.some((m) => m.people.includes(member.id)))
      .map((member) => member.shortName);
    setDeleteRequest(
      momentsDeletion(
        mine,
        items.length - mine.length,
        albumNames,
        family.storesInDrive,
        handleMomentDeleted,
      ),
    );
  };

  /** Asks the server what would go, because the timeline here may not hold the whole album. */
  const handleRequestDeleteAlbum = async (member: FamilyMember) => {
    const preview = await api.getAlbumDeletion(member.id);
    setDeleteRequest(
      albumDeletion(member, preview, family?.storesInDrive ?? false, () => {
        setMemoriesVersion((v) => v + 1);
        timelinePager.markStale();
        albumPager.reload();
        // Deleted either way; at worst the page shows it only after a reload.
        return loadAppData().catch(() => undefined);
      }),
    );
  };

  const handleMarkAllRead = async () => {
    setNotifications((prev) => prev.map((n) => ({ ...n, unread: false })));
    try {
      await api.markAllNotificationsRead();
    } catch {
      void api.getNotifications().then(setNotifications).catch(() => undefined);
    }
  };

  const handleOpenNotification = (notif: NotificationItem) => {
    setNotifications((prev) =>
      prev.map((n) => (n.id === notif.id ? { ...n, unread: false } : n)),
    );
    void api.markNotificationRead(notif.id).catch(() => undefined);
    if (notif.momentId) void openMoment(notif.momentId, notif.kind === 'comment');
    else setScreen('timeline');
  };

  const handleToggleSubscriber = async (subscriberId: string) => {
    const current = subscribers.find((s) => s.id === subscriberId);
    if (!current) return;
    const nextEnabled = !current.enabled;
    setSubscribers((prev) =>
      prev.map((sub) =>
        sub.id === subscriberId ? { ...sub, enabled: nextEnabled } : sub,
      ),
    );
    try {
      await api.updateSubscriber(subscriberId, { enabled: nextEnabled });
    } catch {
      setSubscribers((prev) =>
        prev.map((sub) =>
          sub.id === subscriberId ? { ...sub, enabled: current.enabled } : sub,
        ),
      );
    }
  };

  const handleToggleMemories = async (subscriberId: string) => {
    const current = subscribers.find((s) => s.id === subscriberId);
    if (!current) return;
    const setMemories = (notifyMemories: boolean) =>
      setSubscribers((prev) =>
        prev.map((sub) => (sub.id === subscriberId ? { ...sub, notifyMemories } : sub)),
      );
    setMemories(!current.notifyMemories);
    try {
      await api.updateSubscriber(subscriberId, { notify_memories: !current.notifyMemories });
    } catch {
      setMemories(current.notifyMemories);
    }
  };

  const handleNavigate = (nextScreen: ScreenId) => {
    if (nextScreen === 'albums' && screen === 'albums') {
      setActiveAlbumMemberId(null);
    }
    setScreen(nextScreen);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const handleLogout = async () => {
    uploadQueue.clear();
    try {
      await api.logout();
    } catch {
      // Proceed to clear client state even if request fails
    }
    setAuthenticated(false);
    setNeedsOnboarding(false);
    setFamily(null);
    setCurrentUserId(null);
    timelinePager.reset();
    albumPager.reset();
    setIsOwner(false);
    setNotifications([]);
    setSubscribers([]);
    setScreen('login');
  };

  if (authLoading) {
    return (
      <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex items-center justify-center">
        <p className="font-body text-body-md text-light-on-surface-variant">読み込み中...</p>
      </div>
    );
  }

  if (!authenticated || !family || !currentUser) {
    return (
      <LoginScreen
        needsOnboarding={needsOnboarding}
        lineDisplayName={lineDisplayName}
        authError={authError}
        onJoinSuccess={() => {
          window.history.replaceState({}, '', '/');
          void bootstrap();
        }}
        onLogout={() => void handleLogout()}
      />
    );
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
        <span className="font-label text-label-md">{family.name}</span>
      </span>
    </header>
  );

  return (
    <FamilyProvider family={family} me={me}>
      <AppShell
        activeScreen={screen === 'login' ? 'timeline' : screen}
        currentUser={currentUser}
        unreadCount={unreadCount}
        activeSubscriberCount={activeSubscriberCount}
        onNavigate={handleNavigate}
        onLogout={() => void handleLogout()}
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
        {screen === 'timeline' && <NotifyInvitation notify={notify} />}

        {screen === 'timeline' && selectedPeopleFilter.length === 0 && (
          <OnThisDaySection
            key={memoriesVersion}
            onOpenLightbox={(items, index) =>
              setLightboxPayload({ moment: items[index], pager: MomentPager.holding(items) })
            }
          />
        )}

        {screen === 'timeline' && (
          <TimelineScreen
            pager={timelinePager}
            order={timelineOrder}
            onOrderChange={setTimelineOrder}
            selectedPeople={selectedPeopleFilter}
            onClearPeopleFilter={() => setSelectedPeopleFilter([])}
            onAddMoment={() => handleNavigate('upload')}
            toastBanner={toastBanner}
            onDismissToast={() => setToastBanner(null)}
            onOpenMemberAlbum={handleOpenMemberAlbum}
            onOpenLightbox={(moment) => setLightboxPayload({ moment, pager: timelinePager })}
            onOpenComments={(moment) =>
              setLightboxPayload({ moment, pager: timelinePager, showComments: true })
            }
            onShareMoments={(items) => void handleShareMoments(items)}
            onSaveMoment={handleSaveOriginal}
            onEditMoment={setEditing}
            onDeleteMoments={handleRequestDeleteMoments}
          />
        )}

        {screen === 'albums' && (
          <MemberAlbumsScreen
            pager={albumPager}
            activeMemberId={activeAlbumMemberId}
            subscribedAlbumIds={subscribedAlbumIds}
            onSelectMember={setActiveAlbumMemberId}
            onToggleAlbumSubscription={(id) => void handleToggleAlbumSubscription(id)}
            onShareAlbum={(member) => void handleShareAlbum(member)}
            onShareMoments={(items) => void handleShareMoments(items)}
            onOpenLightbox={(moment, titleOverride) =>
              setLightboxPayload({ moment, pager: albumPager, titleOverride })
            }
            onDeleteMoments={handleRequestDeleteMoments}
            onDeleteAlbum={handleRequestDeleteAlbum}
          />
        )}

        {screen === 'upload' && (
          <UploadMediaScreen
            queue={uploadQueue}
            activeSubscriberCount={activeSubscriberCount}
            onViewTimeline={() => {
              // Old photos would be far down by date taken; here they are on top.
              setTimelineOrder('posted');
              setSelectedPeopleFilter([]);
              handleNavigate('timeline');
            }}
          />
        )}

        {screen === 'notifications' && <NotifySetting notify={notify} />}

        {screen === 'notifications' && (
          <NotificationsScreen
            currentUser={currentUser}
            notifications={notifications}
            subscribers={subscribers}
            channels={channels}
            onMarkAllRead={() => void handleMarkAllRead()}
            onOpenNotification={handleOpenNotification}
            onToggleSubscriber={(id) => void handleToggleSubscriber(id)}
            onRequestDelete={setDeleteRequest}
            onNotificationDeleted={(id) =>
              setNotifications((prev) => prev.filter((n) => n.id !== id))
            }
            onToggleMemories={(id) => void handleToggleMemories(id)}
            onLogout={() => void handleLogout()}
          />
        )}
      </AppShell>

      {notify && <NotifyGuide notify={notify} />}

      <ShareSheetModal
        payload={sharePayload}
        onClose={() => setSharePayload(null)}
      />

      {lightboxPayload && (
        <MediaLightboxModal
          payload={lightboxPayload}
          onClose={() => setLightboxPayload(null)}
          onMomentChange={(moment) =>
            setLightboxPayload({ ...lightboxPayload, moment, showComments: false })
          }
          onShareMoment={(moment) => void handleShareMoments([moment])}
          onSaveMoment={handleSaveOriginal}
          onEditMoment={setEditing}
          onDeleteMoment={(moment) => handleRequestDeleteMoments([moment])}
        />
      )}

      {saving && <SaveOriginalModal moment={saving} onClose={() => setSaving(null)} />}

      {editing && (
        <EditMomentModal
          moment={editing}
          onSave={(change) => handleSaveMoment(editing, change)}
          onClose={() => setEditing(null)}
        />
      )}

      {deleteRequest && (
        <ConfirmDeleteModal request={deleteRequest} onClose={() => setDeleteRequest(null)} />
      )}
    </FamilyProvider>
  );
}
