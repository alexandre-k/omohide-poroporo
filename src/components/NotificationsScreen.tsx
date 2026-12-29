import { useState } from 'react';
import { notificationDeletion } from '../deletion';
import { useFamily } from '../family';
import type { DeleteRequest, FamilyMember, NotificationItem, SubscriberDevice } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';
import { ShareLinksSection } from './ShareLinksSection';

interface NotificationsScreenProps {
  currentUser: FamilyMember;
  notifications: NotificationItem[];
  subscribers: SubscriberDevice[];
  channels?: { line_messaging: boolean; ntfy: boolean };
  onMarkAllRead: () => void;
  onOpenNotification: (notification: NotificationItem) => void;
  onToggleSubscriber: (subscriberId: string) => void;
  onRequestDelete: (request: DeleteRequest) => void;
  onNotificationDeleted: (id: string) => void;
  onToggleMemories: (subscriberId: string) => void;
  onLogout: () => void;
}

interface SwitchProps {
  checked: boolean;
  label: string;
  disabled?: boolean;
  onToggle: () => void;
}

function Switch({ checked, label, disabled = false, onToggle }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={onToggle}
      className={`w-11 h-6 rounded-full p-gutter-xs flex items-center transition-colors shrink-0 disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
        checked ? 'bg-light-primary justify-end' : 'bg-light-outline-variant justify-start'
      }`}
    >
      <span className="w-4 h-4 rounded-full bg-light-on-primary block" />
    </button>
  );
}

export function NotificationsScreen({
  currentUser,
  notifications,
  subscribers,
  channels,
  onMarkAllRead,
  onOpenNotification,
  onToggleSubscriber,
  onRequestDelete,
  onNotificationDeleted,
  onToggleMemories,
  onLogout,
}: NotificationsScreenProps) {
  const { name: familyName } = useFamily();
  const [showPopupPreview, setShowPopupPreview] = useState(true);
  const unreadCount = notifications.filter((n) => n.unread).length;

  return (
    <div className="flex flex-col gap-gutter-xl animate-surface-enter">
      {/* Live Pop-up Notification Preview */}
      {showPopupPreview && (
        <div
          role="status"
          aria-live="polite"
          className="w-full flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md rounded-lg bg-light-inverse-surface text-light-inverse-on-surface shadow-md"
        >
          <div className="flex items-center gap-gutter-sm min-w-0">
            <Icon
              name="notifications_active"
              size={20}
              filled
              className="text-light-inverse-primary"
            />
            <div className="flex flex-col min-w-0">
              <span className="font-label text-label-md text-light-inverse-on-surface">
                ポップアップ通知がオンです
              </span>
              <span className="font-body text-body-sm text-light-inverse-on-surface/80">
                新しい写真や動画が追加されると登録メンバーに通知されます
              </span>
            </div>
          </div>
          <button
            type="button"
            onClick={() => setShowPopupPreview(false)}
            aria-label="通知を閉じる"
            className="inline-flex items-center justify-center w-8 h-8 rounded-full hover:bg-light-inverse-on-surface/15 text-light-inverse-on-surface shrink-0 transition-colors"
          >
            <Icon name="close" size={18} />
          </button>
        </div>
      )}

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
              className="font-label text-label-md text-light-primary hover:underline disabled:opacity-45 disabled:no-underline whitespace-nowrap"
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
                  className="flex-1 min-w-0 text-left p-gutter-md flex items-center gap-gutter-md"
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
                    className="w-12 h-12 rounded object-cover shrink-0 border border-light-outline-variant"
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
                    className="shrink-0 mr-gutter-sm inline-flex items-center justify-center w-10 h-10 rounded-full text-light-on-surface-variant hover:text-light-error hover:bg-light-error-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-error"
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
                {familyName}の共有アカウントに登録された全員に、新しい写真や動画の追加時に通知が届きます。
              </p>
              {channels?.line_messaging && (
                <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                  「あの日の思い出」は、過去の同じ日に撮った写真や動画があるとき、朝9時ごろにLINEでお届けします。新しい投稿のお知らせを優先するため、お休みする日もあります。
                </p>
              )}
              {channels && (
                <div className="flex items-center gap-gutter-xs flex-wrap pt-gutter-xs">
                  <span
                    className={`px-gutter-sm py-0.5 rounded-full font-label text-label-sm border ${
                      channels.line_messaging
                        ? 'bg-light-primary/10 text-light-primary border-light-primary/30'
                        : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant'
                    }`}
                  >
                    LINE通知: {channels.line_messaging ? '有効' : '未設定'}
                  </span>
                  <span
                    className={`px-gutter-sm py-0.5 rounded-full font-label text-label-sm border ${
                      channels.ntfy
                        ? 'bg-light-primary/10 text-light-primary border-light-primary/30'
                        : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant'
                    }`}
                  >
                    ntfy: {channels.ntfy ? '有効' : '未設定'}
                  </span>
                </div>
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
                  {channels?.line_messaging && (
                    <div className="flex items-center justify-between gap-gutter-md">
                      <span className="font-body text-body-sm text-light-on-surface-variant">
                        あの日の思い出（LINE）
                      </span>
                      <Switch
                        checked={sub.enabled && sub.notifyMemories}
                        label={`${sub.name}に「あの日の思い出」をLINEで届ける`}
                        disabled={!sub.enabled}
                        onToggle={() => onToggleMemories(sub.id)}
                      />
                    </div>
                  )}
                </div>
              ))}
            </div>
          </section>

          <ShareLinksSection onRequestDelete={onRequestDelete} />

          {/* Signed-in Account Switcher (gives mobile users direct path to Login OAuth screen) */}
          <section className="lg:hidden bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex items-center justify-between gap-gutter-md">
            <div className="flex items-center gap-gutter-sm min-w-0">
              <SafeImage
                src={currentUser.avatar}
                alt={currentUser.fullName}
                fallbackLabel={currentUser.shortName.slice(0, 1)}
                className="w-10 h-10 rounded-full object-cover border border-light-outline-variant shrink-0"
              />
              <div className="min-w-0">
                <p className="font-title text-title-sm text-light-on-surface truncate">
                  {currentUser.fullName}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={onLogout}
              className="shrink-0 inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-primary font-label text-label-md hover:border-light-primary transition-colors whitespace-nowrap"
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
