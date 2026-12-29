import { useMemo, useState } from 'react';
import {
  FAMILY_MEMBERS,
  FAMILY_NAME,
  MEMBER_MAP,
  getMemberCounts,
} from '../data/keepsakeData';
import type { FamilyMember, MemberId, MomentItem } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface MemberAlbumsScreenProps {
  moments: MomentItem[];
  activeMemberId: MemberId | null;
  subscribedAlbumIds: MemberId[];
  onSelectMember: (memberId: MemberId | null) => void;
  onToggleAlbumSubscription: (memberId: MemberId) => void;
  onShareAlbum: (member: FamilyMember) => void;
  onShareMoments: (items: MomentItem[]) => void;
  onOpenLightbox: (items: MomentItem[], index: number, titleOverride?: string) => void;
}

export function MemberAlbumsScreen({
  moments,
  activeMemberId,
  subscribedAlbumIds,
  onSelectMember,
  onToggleAlbumSubscription,
  onShareAlbum,
  onShareMoments,
  onOpenLightbox,
}: MemberAlbumsScreenProps) {
  const [mediaFilter, setMediaFilter] = useState<'all' | 'photo' | 'video'>('all');
  const [selectMode, setSelectMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);

  const totalCount = useMemo(() => {
    const base = FAMILY_MEMBERS.reduce(
      (sum, m) => sum + m.basePhotoCount + m.baseVideoCount,
      0,
    );
    const extra = moments.filter((m) => !['m1', 'm2', 'm3', 'm4'].includes(m.id)).length;
    return base + extra;
  }, [moments]);

  const activeMember = activeMemberId ? MEMBER_MAP[activeMemberId] : null;

  const memberMoments = useMemo(() => {
    if (!activeMemberId) return [];
    return moments.filter((m) => m.people.includes(activeMemberId));
  }, [moments, activeMemberId]);

  const visibleMemberMoments = useMemo(() => {
    if (mediaFilter === 'all') return memberMoments;
    return memberMoments.filter((m) => m.type === mediaFilter);
  }, [memberMoments, mediaFilter]);

  const handleBack = () => {
    setMediaFilter('all');
    setSelectMode(false);
    setSelectedIds([]);
    onSelectMember(null);
  };

  const toggleSelectMode = () => {
    setSelectMode((prev) => {
      if (prev) setSelectedIds([]);
      return !prev;
    });
  };

  const togglePhotoSelection = (id: string) => {
    setSelectedIds((prev) => {
      if (prev.includes(id)) return prev.filter((item) => item !== id);
      if (prev.length >= 5) return prev;
      return [...prev, id];
    });
  };

  const handleShareSelected = () => {
    const items = visibleMemberMoments.filter((m) => selectedIds.includes(m.id));
    if (items.length > 0) onShareMoments(items);
  };

  if (!activeMember) {
    return (
      <section
        aria-labelledby="albums-heading"
        className="flex flex-col gap-gutter-lg animate-surface-enter"
      >
        <div className="flex flex-col gap-gutter-xs">
          <h2
            id="albums-heading"
            className="font-headline text-headline-md text-light-on-surface"
          >
            家族ごとのアルバム
          </h2>
          <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
            {FAMILY_NAME}のメンバーごとに、タイムラインの思い出が自動で整理されます。
          </p>
        </div>

        {/* 2-Column Mobile / 4-Column Desktop Member Album Grid */}
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-gutter-md items-stretch">
          {FAMILY_MEMBERS.map((member) => {
            const counts = getMemberCounts(member, moments);
            return (
              <div
                key={member.id}
                role="button"
                tabIndex={0}
                onClick={() => onSelectMember(member.id)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onSelectMember(member.id);
                  }
                }}
                className="h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-sm shadow-sm hover:border-light-primary transition-colors flex flex-col gap-gutter-sm cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <div className="relative w-full aspect-square rounded bg-light-surface-container overflow-hidden">
                  <SafeImage
                    src={member.coverImage}
                    alt={`${member.fullName}のアルバムカバー`}
                    className="w-full h-full object-cover"
                  />
                  <SafeImage
                    src={member.avatar}
                    alt={member.fullName}
                    fallbackLabel={member.shortName.slice(0, 1)}
                    className="absolute bottom-gutter-xs left-gutter-xs w-8 h-8 rounded-full object-cover border-2 border-light-surface-container-lowest"
                  />
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onShareAlbum(member);
                    }}
                    aria-label={`${member.fullName}のアルバムリンクを共有`}
                    className="absolute top-gutter-xs right-gutter-xs w-8 h-8 rounded-full bg-light-surface-container-lowest/90 text-light-on-surface border border-light-outline-variant flex items-center justify-center hover:border-light-primary hover:text-light-primary transition-colors"
                  >
                    <Icon name="ios_share" size={16} />
                  </button>
                </div>
                <div className="px-gutter-xs pb-gutter-xs flex flex-col gap-gutter-xs">
                  <h3 className="font-title text-title-md text-light-on-surface truncate">
                    {member.fullName}
                  </h3>
                  <p className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
                    写真 {counts.photos} · 動画 {counts.videos}
                  </p>
                </div>
              </div>
            );
          })}
        </div>

        {/* Shared Account Summary Strip */}
        <div className="bg-light-surface-container-low border border-light-outline-variant rounded-md px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-sm">
          <div className="flex items-center gap-gutter-sm">
            <Icon name="auto_awesome" size={20} className="text-light-primary" />
            <span className="font-body text-body-md text-light-on-surface tabular-nums">
              家族{FAMILY_MEMBERS.length}人 · {totalCount}件の思い出
            </span>
          </div>
          <span className="font-label text-label-md text-light-on-surface-variant whitespace-nowrap">
            共有中
          </span>
        </div>
      </section>
    );
  }

  const activeCounts = getMemberCounts(activeMember, moments);
  const isSubscribed = subscribedAlbumIds.includes(activeMember.id);

  return (
    <section
      aria-labelledby="detail-member-name"
      className="flex flex-col gap-gutter-lg animate-surface-enter"
    >
      <div className="flex items-center justify-between gap-gutter-sm">
        <button
          type="button"
          onClick={handleBack}
          className="inline-flex items-center gap-gutter-xs text-light-primary font-label text-label-lg hover:underline whitespace-nowrap"
        >
          <Icon name="arrow_back" size={20} />
          <span>すべてのアルバム</span>
        </button>

        <button
          type="button"
          aria-pressed={isSubscribed}
          onClick={() => onToggleAlbumSubscription(activeMember.id)}
          className={`inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
            isSubscribed
              ? 'bg-light-primary text-light-on-primary'
              : 'bg-light-surface-container-low text-light-on-surface-variant border border-light-outline-variant hover:border-light-primary'
          }`}
        >
          <Icon
            name={isSubscribed ? 'notifications_active' : 'notifications_off'}
            size={16}
            filled={isSubscribed}
          />
          <span className="font-label text-label-md">
            {isSubscribed ? '通知オン' : '通知オフ'}
          </span>
        </button>
      </div>

      {/* Member Identity Card */}
      <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex items-center justify-between gap-gutter-md">
        <div className="flex items-center gap-gutter-md min-w-0">
          <SafeImage
            src={activeMember.avatar}
            alt={activeMember.fullName}
            fallbackLabel={activeMember.shortName.slice(0, 1)}
            className="w-16 h-16 rounded-full object-cover border border-light-outline-variant shrink-0"
          />
          <div className="flex flex-col gap-gutter-xs min-w-0">
            <h2
              id="detail-member-name"
              className="font-headline text-headline-md text-light-on-surface truncate"
            >
              {activeMember.fullName}
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
              写真 {activeCounts.photos}枚 · 動画 {activeCounts.videos}本 · {FAMILY_NAME}
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => onShareAlbum(activeMember)}
          aria-label="アルバムリンクを共有"
          className="shrink-0 inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant hover:border-light-primary transition-colors whitespace-nowrap"
        >
          <Icon name="ios_share" size={16} />
          <span className="font-label text-label-md">共有</span>
        </button>
      </div>

      {/* Media Type Filter Chips + Multi-Select Toggle */}
      <div className="flex items-center justify-between gap-gutter-sm flex-wrap">
        <div className="flex items-center gap-gutter-sm">
          {(
            [
              { id: 'all', label: 'すべて' },
              { id: 'photo', label: '写真' },
              { id: 'video', label: '動画' },
            ] as const
          ).map((chip) => {
            const active = mediaFilter === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                aria-pressed={active}
                onClick={() => setMediaFilter(chip.id)}
                className={`px-gutter-md py-gutter-xs rounded-full font-label text-label-md transition-colors whitespace-nowrap ${
                  active
                    ? 'bg-light-primary text-light-on-primary'
                    : 'bg-light-surface-container-low text-light-on-surface-variant border border-light-outline-variant hover:border-light-primary hover:text-light-primary'
                }`}
              >
                {chip.label}
              </button>
            );
          })}
        </div>

        <button
          type="button"
          aria-pressed={selectMode}
          onClick={toggleSelectMode}
          className={`inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border font-label text-label-md transition-colors whitespace-nowrap ${
            selectMode
              ? 'bg-light-primary text-light-on-primary border-light-primary'
              : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:border-light-primary hover:text-light-primary'
          }`}
        >
          <Icon name="check_circle" size={16} filled={selectMode} />
          <span>{selectMode ? '完了' : '選択 (1–5)'}</span>
        </button>
      </div>

      {/* Member Moments Grid */}
      {visibleMemberMoments.length === 0 ? (
        <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-xl text-center">
          <p className="font-body text-body-md text-light-on-surface-variant">
            このフィルターに一致する写真・動画はまだありません。
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-2 lg:grid-cols-3 gap-gutter-md">
          {visibleMemberMoments.map((item, idx) => {
            const isSelected = selectedIds.includes(item.id);
            return (
              <article
                key={item.id}
                className={`bg-light-surface-container-lowest border rounded-md p-gutter-xs shadow-sm flex flex-col gap-gutter-xs transition-colors ${
                  isSelected ? 'border-light-primary' : 'border-light-outline-variant'
                }`}
              >
                <div className="relative w-full aspect-square rounded overflow-hidden bg-light-surface-container">
                  <button
                    type="button"
                    onClick={() => {
                      if (selectMode) {
                        togglePhotoSelection(item.id);
                      } else {
                        onOpenLightbox(visibleMemberMoments, idx, activeMember.fullName);
                      }
                    }}
                    aria-label={item.type === 'video' ? '動画を全画面で開く' : '写真を全画面で開く'}
                    className="w-full h-full block group focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
                  >
                    <SafeImage
                      src={item.imageUrl}
                      alt={item.title}
                      className="w-full h-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
                    />
                  </button>

                  {!selectMode ? (
                    <button
                      type="button"
                      onClick={() => onShareMoments([item])}
                      aria-label="写真を共有"
                      className="absolute top-gutter-xs right-gutter-xs w-7 h-7 rounded-full bg-light-surface-container-lowest/90 text-light-on-surface border border-light-outline-variant flex items-center justify-center hover:border-light-primary hover:text-light-primary transition-colors"
                    >
                      <Icon name="ios_share" size={14} />
                    </button>
                  ) : (
                    <button
                      type="button"
                      aria-pressed={isSelected}
                      aria-label="写真を選択"
                      onClick={() => togglePhotoSelection(item.id)}
                      className={`absolute top-gutter-xs right-gutter-xs w-7 h-7 rounded-full border flex items-center justify-center transition-colors ${
                        isSelected
                          ? 'bg-light-primary text-light-on-primary border-light-primary'
                          : 'bg-light-surface-container-lowest/90 text-light-on-surface border-light-outline-variant'
                      }`}
                    >
                      <Icon
                        name={isSelected ? 'check_circle' : 'radio_button_unchecked'}
                        size={16}
                        filled={isSelected}
                      />
                    </button>
                  )}

                  {item.type === 'video' && (
                    <div className="pointer-events-none absolute bottom-gutter-xs right-gutter-xs inline-flex items-center gap-gutter-xs px-gutter-sm py-gutter-xs rounded-full bg-light-inverse-surface text-light-inverse-on-surface">
                      <Icon name="play_arrow" size={14} filled />
                      <span className="font-mono text-mono-sm tabular-nums">
                        {item.duration ?? '0:24'}
                      </span>
                    </div>
                  )}
                </div>
                <span className="font-body text-body-sm text-light-on-surface-variant px-gutter-xs pb-gutter-xs tabular-nums">
                  {item.shortDate}
                </span>
              </article>
            );
          })}
        </div>
      )}

      {/* Floating Multi-Select Share Bar */}
      {selectMode && selectedIds.length > 0 && (
        <div className="fixed bottom-20 lg:bottom-8 left-1/2 -translate-x-1/2 w-[calc(100%-2rem)] max-w-sm z-30 bg-light-inverse-surface text-light-inverse-on-surface rounded-full px-gutter-lg py-gutter-sm shadow-lg flex items-center justify-between gap-gutter-sm animate-sheet-up">
          <span className="font-label text-label-md tabular-nums whitespace-nowrap">
            {selectedIds.length}枚選択中（最大5枚）
          </span>
          <button
            type="button"
            onClick={handleShareSelected}
            className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors whitespace-nowrap"
          >
            <Icon name="ios_share" size={16} />
            <span>共有</span>
          </button>
        </div>
      )}
    </section>
  );
}
