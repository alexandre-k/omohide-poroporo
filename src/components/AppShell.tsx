import type { ReactNode } from 'react';
import { useFamily } from '../family';
import type { FamilyMember, ScreenId } from '../types';
import { Icon } from './Icon';
import { ProblemBanner } from './ProblemBanner';
import { SafeImage } from './SafeImage';

interface AppShellProps {
  activeScreen: Exclude<ScreenId, 'login' | 'family'>;
  currentUser: FamilyMember;
  unreadCount: number;
  activeSubscriberCount: number;
  onNavigate: (screen: ScreenId) => void;
  onLogout: () => void;
  headerExtras?: ReactNode;
  mobileHeaderOverride?: ReactNode;
  children: ReactNode;
}

export function AppShell({
  activeScreen,
  currentUser,
  unreadCount,
  activeSubscriberCount,
  onNavigate,
  onLogout,
  headerExtras,
  mobileHeaderOverride,
  children,
}: AppShellProps) {
  const { name: familyName } = useFamily();
  const navItems: Array<{
    id: Exclude<ScreenId, 'login' | 'family'>;
    label: string;
    icon: string;
    desktopOnly?: boolean;
  }> = [
    { id: 'timeline', label: 'タイムライン', icon: 'auto_stories' },
    { id: 'albums', label: 'アルバム', icon: 'photo_library' },
    { id: 'upload', label: '追加', icon: 'add_circle' },
    { id: 'notifications', label: '通知', icon: 'notifications', desktopOnly: true },
  ];

  return (
    <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex">
      {/* Desktop Persistent Editorial Rail */}
      <aside className="hidden lg:flex lg:flex-col lg:w-64 lg:shrink-0 sticky top-0 h-screen bg-light-surface-container-lowest border-r border-light-outline-variant px-gutter-lg py-gutter-xl justify-between">
        <div className="flex flex-col gap-gutter-xl">
          <div className="flex flex-col gap-gutter-sm px-gutter-sm">
            <button
              type="button"
              onClick={() => onNavigate('timeline')}
              className="flex items-center gap-gutter-sm text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary rounded-md"
            >
              <span className="w-9 h-9 rounded-full bg-light-primary text-light-on-primary flex items-center justify-center shadow-sm">
                <Icon name="auto_stories" size={20} filled />
              </span>
              <span className="font-headline text-[19px] leading-tight font-semibold text-light-on-surface whitespace-nowrap">
                おもひでぽろぽろ
              </span>
            </button>

            <button
              type="button"
              onClick={() => onNavigate('notifications')}
              aria-label={`共有ファミリーアカウント：${familyName}（${activeSubscriberCount}人が通知オン）`}
              className="self-start inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant hover:bg-light-surface-container transition-colors whitespace-nowrap"
            >
              <Icon name="family_restroom" size={16} className="text-light-primary" />
              <span className="font-label text-label-md">{familyName}</span>
            </button>
          </div>

          <nav aria-label="メインナビゲーション（デスクトップ）" className="flex flex-col gap-gutter-xs">
            {navItems.map((item) => {
              const active = activeScreen === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onNavigate(item.id)}
                  aria-current={active ? 'page' : undefined}
                  className={`w-full flex items-center justify-between gap-gutter-sm px-gutter-md py-gutter-sm rounded-full font-label text-label-lg transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    active
                      ? 'bg-light-surface-container text-light-primary'
                      : 'text-light-on-surface-variant hover:bg-light-surface-container-low hover:text-light-on-surface'
                  }`}
                >
                  <span className="flex items-center gap-gutter-md">
                    <Icon name={item.icon} size={22} filled={active} />
                    <span>{item.id === 'upload' ? '思い出を追加' : item.label}</span>
                  </span>
                  {item.id === 'notifications' && unreadCount > 0 && (
                    <span className="font-mono text-mono-sm px-2 py-0.5 rounded-full bg-light-primary text-light-on-primary tabular-nums">
                      {unreadCount}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        {/* Active Family Account Footer */}
        <div className="border-t border-light-outline-variant pt-gutter-md flex flex-col gap-gutter-sm">
          <div className="flex items-center gap-gutter-sm px-gutter-xs">
            <SafeImage
              src={currentUser.avatar}
              alt={currentUser.shortName}
              fallbackLabel={currentUser.shortName.slice(0, 1)}
              className="w-10 h-10 rounded-full object-cover border border-light-outline-variant shrink-0"
            />
            <div className="min-w-0 flex-1">
              <p className="font-title text-title-sm text-light-on-surface truncate">
                {currentUser.shortName}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onLogout}
            className="w-full inline-flex items-center justify-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-on-surface-variant font-label text-label-md hover:border-light-primary hover:text-light-primary transition-colors whitespace-nowrap"
          >
            <Icon name="logout" size={16} />
            <span>アカウント切り替え</span>
          </button>
        </div>
      </aside>

      {/* Main Column */}
      <div className="flex-1 min-w-0 flex flex-col relative w-full max-w-md mx-auto lg:max-w-none lg:mx-0">
        {/* Mobile & Tablet Sticky Header (exact Stitch design) */}
        {mobileHeaderOverride ? (
          <div className="lg:hidden sticky top-0 z-30">{mobileHeaderOverride}</div>
        ) : (
          <header className="lg:hidden sticky top-0 z-30 bg-light-surface border-b border-light-outline-variant px-page-margin pt-gutter-md pb-gutter-sm flex flex-col gap-gutter-sm">
            <div className="flex items-center justify-between gap-gutter-sm">
              <div className="flex items-center gap-gutter-sm min-w-0">
                <h1 className="font-headline text-[19px] sm:text-headline-lg-mobile leading-tight font-semibold text-light-on-surface whitespace-nowrap">
                  おもひでぽろぽろ
                </h1>
                <button
                  type="button"
                  onClick={() => onNavigate('notifications')}
                  aria-label={`共有ファミリーアカウント：${familyName}（${activeSubscriberCount}人が通知オン）`}
                  className="tap inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant hover:bg-light-surface-container transition-colors whitespace-nowrap min-w-0"
                >
                  <Icon name="family_restroom" size={16} className="text-light-primary" />
                  <span className="font-label text-label-md truncate">{familyName}</span>
                </button>
              </div>

              <button
                type="button"
                onClick={() => onNavigate('notifications')}
                aria-label={
                  unreadCount > 0
                    ? `通知：新しい投稿が${unreadCount}件あります`
                    : '通知'
                }
                className="relative inline-flex items-center justify-center w-11 h-11 rounded-full bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant hover:bg-light-surface-container-low transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <Icon name="notifications" size={22} />
                {unreadCount > 0 && (
                  <span className="absolute top-2 right-2 w-2 h-2 rounded-full bg-light-primary border-2 border-light-surface-container-lowest box-content" />
                )}
              </button>
            </div>
            {headerExtras}
          </header>
        )}

        {/* Desktop Optional Filter Strip Header */}
        {headerExtras && (
          <div className="hidden lg:block sticky top-0 z-20 bg-light-surface/95 backdrop-blur-sm border-b border-light-outline-variant px-gutter-xl py-gutter-md">
            <div className="max-w-5xl mx-auto w-full">{headerExtras}</div>
          </div>
        )}

        {/* Scrollable Content */}
        <main className="flex-1 w-full max-w-5xl mx-auto px-page-margin lg:px-gutter-xl pt-gutter-lg lg:pt-gutter-xl pb-28 lg:pb-section">
          <ProblemBanner />
          {children}
        </main>

        {/* Mobile Bottom Tab Bar (exact Stitch 3-tab structure) */}
        <nav
          aria-label="メインナビゲーション"
          className="lg:hidden fixed bottom-0 left-1/2 -translate-x-1/2 w-full max-w-md z-30 bg-light-surface-container-lowest border-t border-light-outline-variant px-gutter-xl py-gutter-sm grid grid-cols-3 items-center"
        >
          {navItems
            .filter((item) => !item.desktopOnly)
            .map((item) => {
              const active = activeScreen === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onNavigate(item.id)}
                  aria-current={active ? 'page' : undefined}
                  className={`flex flex-col items-center justify-center gap-gutter-xs py-gutter-xs transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary rounded-md ${
                    active
                      ? 'text-light-primary'
                      : 'text-light-on-surface-variant hover:text-light-on-surface'
                  }`}
                >
                  <Icon name={item.icon} size={24} filled={active} />
                  <span className="font-label text-label-md">{item.label}</span>
                </button>
              );
            })}
        </nav>
      </div>
    </div>
  );
}
