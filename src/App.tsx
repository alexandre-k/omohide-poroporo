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
import { ConnectionNotice } from './components/ConnectionNotice';
import { MomentDetailsModal } from './components/MomentDetailsModal';
import { EditMomentModal } from './components/EditMomentModal';
import { FamilyScreen } from './components/FamilyScreen';
import { Icon } from './components/Icon';
import { LoginScreen } from './components/LoginScreen';
import { MediaLightboxModal } from './components/MediaLightboxModal';
import { MemberAlbumsScreen } from './components/MemberAlbumsScreen';
import { NewVersionNotice } from './components/NewVersionNotice';
import { NotificationsScreen } from './components/NotificationsScreen';
import { SaveOriginalModal } from './components/SaveOriginalModal';
import { ShareSheetModal } from './components/ShareSheetModal';
import { OnThisDaySection } from './components/OnThisDaySection';
import { TimelineFilterStrip, TimelineScreen } from './components/TimelineScreen';
import { UploadMediaScreen } from './components/UploadMediaScreen';
import { albumDeletion, momentsDeletion } from './deletion';
import { forget, setUp as setUpDirect, usesDrive } from './direct/device';
import { FamilyProvider } from './family';
import { NotifyInvitation, NotifyOffer, NotifySetting } from './notify/NotifyCards';
import { NotifyGuide } from './notify/NotifyGuide';
import { useNotify } from './notify/useNotify';
import { rememberPlace, takePlace } from './place';
import { enterFullscreen } from './slideshow/screen';
import { Slideshow } from './slideshow/Slideshow';
import { countLabel, notificationLabel } from './upload/labels';
import type { BatchResult } from './upload/queue';
import { useUploadQueue } from './upload/useUploadQueue';
import { useFreshPage } from './useFreshPage';
import { albumShareSheet, momentShareSheet } from './utils/shareSheet';
import type {
  DeleteRequest,
  Family,
  FamilyMember,
  LightboxPayload,
  MemberId,
  MomentItem,
  NotificationItem,
  People,
  ScreenId,
  ShareSheetPayload,
  SubscriberDevice,
  ToastBanner,
} from './types';
import { MomentPager, neighbour } from './utils/momentPages';
import { download, needsShareSheet } from './utils/saveOriginal';
import { inOrder, isNarrowed, narrow, WHOLE_TIMELINE } from './utils/timelineView';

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
  const [timelineView, setTimelineView] = useState(WHOLE_TIMELINE);
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);
  const [subscribers, setSubscribers] = useState<SubscriberDevice[]>([]);
  const [subscribedAlbumIds, setSubscribedAlbumIds] = useState<MemberId[]>([]);

  const [activeAlbumMemberId, setActiveAlbumMemberId] = useState<MemberId | null>(null);
  const [toastBanner, setToastBanner] = useState<ToastBanner | null>(null);
  const [sharePayload, setSharePayload] = useState<ShareSheetPayload | null>(null);
  const [lightboxPayload, setLightboxPayload] = useState<LightboxPayload | null>(null);
  const [detailsOf, setDetailsOf] = useState<MomentItem | null>(null);
  const [editing, setEditing] = useState<MomentItem | null>(null);
  const [saving, setSaving] = useState<MomentItem | null>(null);
  const [deleteRequest, setDeleteRequest] = useState<DeleteRequest | null>(null);
  // The photos from past years load on their own, so an edit or a delete has them load again.
  const [memoriesVersion, setMemoriesVersion] = useState(0);

  // A tablet's home screen can open the frame directly, at /?slideshow
  const [slideshow, setSlideshow] = useState<{ startWith?: string } | null>(() =>
    new URLSearchParams(window.location.search).has('slideshow') ? {} : null,
  );
  // Lives here and not in the upload screen, so that it goes on while other screens are open.
  const uploadQueue = useUploadQueue();

  const notify = useNotify(authenticated ? currentUserId : null);
  const keepPlace = () => {
    if (!authenticated) return;
    rememberPlace({
      screen,
      albumId: activeAlbumMemberId,
      view: timelineView,
      toast: toastBanner,
    });
  };
  const waitsWithNewVersion = useFreshPage({
    // On a phone, choosing photos for the upload leaves the page, and it must still be there after.
    isBusy: () =>
      slideshow !== null ||
      lightboxPayload !== null ||
      screen === 'upload' ||
      needsOnboarding ||
      uploadQueue.getState().items.length > 0,
    screen: `${screen} ${activeAlbumMemberId ?? ''}`,
    onLoad: keepPlace,
  });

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
      setTimelineView(inOrder(WHOLE_TIMELINE, 'posted'));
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
      setUpDirect(me.direct_reading && me.member !== null);
      if (me.authenticated && me.member && !me.needs_onboarding) {
        setNeedsOnboarding(false);
        setCurrentUserId(me.member.id);
        setIsOwner(me.member.role === 'owner');
        await loadAppData();
        setAuthenticated(true);
        const place = takePlace();
        setScreen(place?.screen ?? 'timeline');
        if (place) {
          setActiveAlbumMemberId(place.albumId);
          setTimelineView(place.view);
          setToastBanner(place.toast);
        }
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
    setTimelineView((view) => {
      if (person === 'all') return narrow(view, { people: [] });
      const people = view.people.includes(person)
        ? view.people.filter((id) => id !== person)
        : [...view.people, person];
      return narrow(view, { people });
    });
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

  const handleShareAlbum = async (member: FamilyMember) =>
    setSharePayload(await albumShareSheet(member));

  const handleShareMoments = async (items: MomentItem[]) => {
    if (items.length > 0) setSharePayload(await momentShareSheet(items));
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
    // A plain download does not ask the service worker, and would come through the server.
    if (needsShareSheet() || usesDrive()) setSaving(moment);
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

  /** A video without a preview got one when it was opened. */
  const handlePreviewMade = (moment: MomentItem) => {
    for (const pager of [timelinePager, albumPager, lightboxPayload?.pager]) pager?.replace(moment);
    setLightboxPayload((prev) =>
      prev?.moment.id === moment.id ? { ...prev, moment } : prev,
    );
    setMemoriesVersion((v) => v + 1);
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

  /** Names, tags and albums are all over the album. */
  const handlePeopleChanged = ({ members }: People) => {
    setTimelineView((view) =>
      narrow(view, { people: view.people.filter((id) => members.some((m) => m.id === id)) }),
    );
    timelinePager.markStale();
    albumPager.markStale();
    setMemoriesVersion((v) => v + 1);
    // Changed either way; at worst the other screens show it only after a reload.
    void loadAppData().catch(() => undefined);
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
    forget();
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
        activeScreen={
          screen === 'login' ? 'timeline' : screen === 'family' ? 'albums' : screen
        }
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
              selectedPeople={timelineView.people}
              onTogglePerson={handleTogglePersonFilter}
            />
          ) : undefined
        }
      >
        {screen !== 'upload' && (
          // Under the bar for what is selected, which takes the same place.
          <div className="fixed bottom-20 lg:bottom-8 left-1/2 -translate-x-1/2 w-[calc(100%-2rem)] max-w-md z-20 pointer-events-none">
            <NewVersionNotice
              show={waitsWithNewVersion}
              queue={uploadQueue}
              onLoad={keepPlace}
            />
            <ConnectionNotice queue={uploadQueue} />
          </div>
        )}

        {screen === 'timeline' && <NotifyInvitation notify={notify} />}

        {screen === 'timeline' && !isNarrowed(timelineView) && !timelineView.jump && (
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
            view={timelineView}
            onViewChange={setTimelineView}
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
            onShowDetails={setDetailsOf}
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
            onOpenSlideshow={() => setSlideshow({})}
            onOpenFamily={() => handleNavigate('family')}
          />
        )}

        {screen === 'family' && (
          <FamilyScreen
            onBack={() => handleNavigate('albums')}
            onRequest={setDeleteRequest}
            onChanged={handlePeopleChanged}
          />
        )}

        {screen === 'upload' && (
          <UploadMediaScreen
            queue={uploadQueue}
            activeSubscriberCount={activeSubscriberCount}
            onViewTimeline={() => {
              // Old photos would be far down by date taken; here they are on top.
              setTimelineView(inOrder(WHOLE_TIMELINE, 'posted'));
              handleNavigate('timeline');
            }}
          />
        )}

        {screen === 'notifications' && <NotifyOffer notify={notify} />}

        {screen === 'notifications' && (
          <NotificationsScreen
            currentUser={currentUser}
            notifications={notifications}
            subscribers={subscribers}
            channels={channels}
            deviceSetting={<NotifySetting notify={notify} />}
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

      {/* Under the frame its video would go on playing. It is back when the frame closes. */}
      {lightboxPayload && !slideshow && (
        <MediaLightboxModal
          payload={lightboxPayload}
          onClose={() => setLightboxPayload(null)}
          onMomentChange={(moment) =>
            setLightboxPayload({ ...lightboxPayload, moment, showComments: false })
          }
          onPreviewMade={handlePreviewMade}
          onShareMoment={(moment) => void handleShareMoments([moment])}
          onSaveMoment={handleSaveOriginal}
          onEditMoment={setEditing}
          onShowDetails={setDetailsOf}
          onDeleteMoment={(moment) => handleRequestDeleteMoments([moment])}
          onFrameMoment={(moment) => {
            // Browsers only allow it in answer to a tap, and this is the tap.
            enterFullscreen(document.documentElement);
            setSlideshow({ startWith: moment.id });
          }}
        />
      )}

      {saving && <SaveOriginalModal moment={saving} onClose={() => setSaving(null)} />}

      {detailsOf && (
        <MomentDetailsModal moment={detailsOf} onClose={() => setDetailsOf(null)} />
      )}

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

      {slideshow && <Slideshow {...slideshow} onClose={() => setSlideshow(null)} />}
    </FamilyProvider>
  );
}
