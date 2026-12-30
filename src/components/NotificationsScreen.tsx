import type { ReactNode } from 'react';
import { notificationDeletion } from '../deletion';
import { useFamily } from '../family';
import type { DeleteRequest, FamilyMember, NotificationItem, SubscriberDevice } from '../types';
import { DirectReadingSection } from './DirectReadingSection';
import { EncryptionSection } from './EncryptionSection';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';
import { ShareLinksSection } from './ShareLinksSection';
import { SpaceSection } from './SpaceSection';
import { Switch } from './Switch';

interface NotificationsScreenProps {
  currentUser: FamilyMember;
  notifications: NotificationItem[];
  subscribers: SubscriberDevice[];
  /** What the server can send through. How it does that is never shown to the family. */
  channels: { line_messaging: boolean; ntfy: boolean };
  /** For the device in use, under the switches for everybody. */
  deviceSetting: ReactNode;
  onMarkAllRead: () => void;
  onOpenNotification: (notification: NotificationItem) => void;
  onToggleSubscriber: (subscriberId: string) => void;
  onRequestDelete: (request: DeleteRequest) => void;
  onNotificationDeleted: (id: string) => void;
  onToggleMemories: (subscriberId: string) => void;
  onLogout: () => void;
}

export function NotificationsScreen({
  currentUser,
  notifications,
  subscribers,
  channels,
  deviceSetting,
  onMarkAllRead,
  onOpenNotification,
  onToggleSubscriber,
  onRequestDelete,
  onNotificationDeleted,
  onToggleMemories,
  onLogout,
}: NotificationsScreenProps) {
  const { me } = useFamily();
  const unreadCount = notifications.filter((n) => n.unread).length;
  const canNotify = channels.line_messaging || channels.ntfy;

  return (
    <div className="flex flex-col gap-gutter-xl animate-surface-enter">
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-gutter-xl items-start">
        {/* Recent Activity Feed */}
        <section
          className="lg:col-span-7 flex flex-col gap-gutter-md"
          aria-labelledby="recent-alerts-heading"
        >
          <div className="flex items-baseline justify-between gap-gutter-sm">
            <h2
              id="recent-alerts-heading"
              className="font-headline text-headline-md text-light-on-surface"
            >
              最近の投稿
            </h2>
            <button
              type="button"
              onClick={onMarkAllRead}
              disabled={unreadCount === 0}
              className="tap font-label text-label-md text-light-primary hover:underline disabled:opacity-45 disabled:no-underline whitespace-nowrap"
            >
              すべて既読にする
            </button>
          </div>

          <div className="flex flex-col gap-gutter-sm">
            {notifications.length === 0 && (
              <p className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-xl text-center font-body text-body-md text-light-on-surface-variant">
                お知らせはまだありません。
              </p>
            )}
            {notifications.map((item) => (
              <div
                key={item.id}
                className={`bg-light-surface-container-lowest border rounded-md shadow-sm flex items-center hover:border-light-primary transition-colors ${
                  item.unread ? 'border-light-primary/40' : 'border-light-outline-variant'
                }`}
              >
                <button
                  type="button"
                  onClick={() => onOpenNotification(item)}
                  className="flex-1 min-w-0 text-left py-gutter-md pl-gutter-md pr-gutter-xs flex items-center gap-gutter-md"
                >
                  <div className="relative shrink-0">
                    <SafeImage
                      src={item.authorAvatar}
                      alt={item.authorName}
                      fallbackLabel={item.authorName.slice(0, 1)}
                      className="w-11 h-11 rounded-full object-cover border border-light-outline-variant"
                    />
                    {item.unread && (
                      <span className="absolute -top-0.5 -right-0.5 w-3 h-3 rounded-full bg-light-primary border-2 border-light-surface-container-lowest" />
                    )}
                  </div>

                  <div className="flex-1 min-w-0 flex flex-col gap-gutter-xs">
                    <p className="font-body text-body-md text-light-on-surface text-pretty">
                      <strong className="font-semibold">{item.authorName}</strong>
                      {item.kind === 'added' ? (
                        <>
                          が<strong className="font-semibold">{item.targetLabel}</strong>の
                          {item.mediaLabel}を追加しました
                        </>
                      ) : item.kind === 'comment' ? (
                        <>があなたの{item.mediaLabel}にコメントしました</>
                      ) : (
                        <>
                          {item.otherHearts > 0 && ` ほか${item.otherHearts}人`}があなたの
                          {item.mediaLabel}にハートを送りました
                        </>
                      )}
                    </p>
                    {item.comment && (
                      <p className="font-body text-body-md text-light-on-surface-variant line-clamp-2">
                        「{item.comment}」
                      </p>
                    )}
                    <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                      {item.timestampLabel}
                    </span>
                  </div>

                  <SafeImage
                    src={item.thumbnailUrl}
                    alt="サムネイル"
                    className="w-14 h-14 rounded object-cover shrink-0"
                  />
                </button>
                {item.canDelete && (
                  <button
                    type="button"
                    onClick={() =>
                      onRequestDelete(
                        notificationDeletion(item, () => onNotificationDeleted(item.id)),
                      )
                    }
                    aria-label="このお知らせを削除"
                    className="shrink-0 mr-gutter-xs inline-flex items-center justify-center w-11 h-11 rounded-full text-light-on-surface-variant hover:text-light-error hover:bg-light-error-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-error"
                  >
                    <Icon name="delete" size={20} />
                  </button>
                )}
              </div>
            ))}
          </div>
        </section>

        {/* Shared Account Subscriber Controls + Mobile Account Switcher */}
        <div className="lg:col-span-5 flex flex-col gap-gutter-xl">
          <section className="flex flex-col gap-gutter-md" aria-labelledby="subscribers-heading">
            <div className="flex flex-col gap-gutter-xs">
              <h2
                id="subscribers-heading"
                className="font-headline text-headline-md text-light-on-surface"
              >
                通知を受け取る家族
              </h2>
              <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                {canNotify
                  ? 'オンにした人に、新しい写真や動画をお知らせします。'
                  : 'いまは通知をお届けできません。新しい写真や動画は、いつもどおりアルバムで見られます。'}
              </p>
              {channels.line_messaging && (
                <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                  「あの日の思い出」は、何年か前の同じ日の写真や動画を、朝9時ごろにお届けします。お休みする日もあります。
                </p>
              )}
            </div>

            <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md divide-y divide-light-outline-variant shadow-sm">
              {subscribers.map((sub) => (
                <div
                  key={sub.id}
                  className="px-gutter-lg py-gutter-md flex flex-col gap-gutter-sm"
                >
                  <div className="flex items-center justify-between gap-gutter-md">
                    <div className="flex items-center gap-gutter-md min-w-0">
                      <SafeImage
                        src={sub.avatar}
                        alt={sub.name}
                        fallbackLabel={sub.name.slice(0, 1)}
                        className="w-10 h-10 rounded-full object-cover border border-light-outline-variant shrink-0"
                      />
                      <div className="flex flex-col min-w-0">
                        <span className="font-title text-title-sm text-light-on-surface truncate">
                          {sub.name}
                        </span>
                        <span className="font-body text-body-sm text-light-on-surface-variant truncate">
                          {sub.roleLabel}
                        </span>
                      </div>
                    </div>
                    <Switch
                      checked={sub.enabled}
                      label={`${sub.name}の通知を切り替え`}
                      onToggle={() => onToggleSubscriber(sub.id)}
                    />
                  </div>
                  {channels.line_messaging && (
                    <div className="flex items-center justify-between gap-gutter-md">
                      <span className="font-body text-body-sm text-light-on-surface-variant">
                        あの日の思い出
                      </span>
                      <Switch
                        checked={sub.enabled && sub.notifyMemories}
                        label={`${sub.name}に「あの日の思い出」を届ける`}
                        disabled={!sub.enabled}
                        onToggle={() => onToggleMemories(sub.id)}
                      />
                    </div>
                  )}
                </div>
              ))}
            </div>
            {deviceSetting}
          </section>

          <ShareLinksSection onRequestDelete={onRequestDelete} />

          {me.isOwner && <EncryptionSection />}
          {me.isOwner && <DirectReadingSection />}
          {me.isOwner && <SpaceSection />}

          {/* Signed-in Account Switcher (gives mobile users direct path to Login OAuth screen) */}
          <section className="lg:hidden bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex items-center justify-between gap-gutter-md">
            <div className="flex items-center gap-gutter-sm min-w-0">
              <SafeImage
                src={currentUser.avatar}
                alt={currentUser.shortName}
                fallbackLabel={currentUser.shortName.slice(0, 1)}
                className="w-10 h-10 rounded-full object-cover border border-light-outline-variant shrink-0"
              />
              <div className="min-w-0">
                <p className="font-title text-title-sm text-light-on-surface truncate">
                  {currentUser.shortName}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={onLogout}
              className="shrink-0 inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-primary font-label text-label-md hover:border-light-primary transition-colors whitespace-nowrap"
            >
              <Icon name="logout" size={16} />
              <span>ログアウト</span>
            </button>
          </section>
        </div>
      </div>
    </div>
  );
}
