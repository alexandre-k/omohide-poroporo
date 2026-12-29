import { useLayoutEffect, useMemo, useState } from 'react';
import { useFamily } from '../family';
import type { MemberId, MomentItem, ToastBanner } from '../types';
import { groupByDay } from '../utils/dates';
import type { MomentOrder, MomentPager } from '../utils/momentPages';
import { useMomentPages } from '../utils/useMomentPages';
import { FamilyPrints } from './FamilyPrints';
import { Icon } from './Icon';
import { LoadMore } from './LoadMore';
import { MomentMenu } from './MomentMenu';
import { ReactionButtons } from './ReactionButtons';
import { SafeImage } from './SafeImage';

interface TimelineFilterStripProps {
  selectedPeople: MemberId[];
  onTogglePerson: (person: MemberId | 'all') => void;
}

export function TimelineFilterStrip({
  selectedPeople,
  onTogglePerson,
}: TimelineFilterStripProps) {
  const { members } = useFamily();
  const isAll = selectedPeople.length === 0;

  return (
    <nav
      aria-label="家族ごとにタイムラインを絞り込む"
      className="flex items-center gap-gutter-md overflow-x-auto no-scrollbar py-gutter-xs"
    >
      <button
        type="button"
        aria-pressed={isAll}
        onClick={() => onTogglePerson('all')}
        className="shrink-0 flex flex-col items-center gap-gutter-xs group focus-visible:outline-none"
      >
        <span
          className={`w-12 h-12 rounded-full flex items-center justify-center bg-light-primary text-light-on-primary ring-offset-2 ring-offset-light-surface transition-all ${
            isAll ? 'ring-2 ring-light-primary' : 'opacity-85 hover:opacity-100'
          }`}
        >
          <Icon name="groups" size={22} />
        </span>
        <span
          className={`font-label text-label-md whitespace-nowrap ${
            isAll ? 'text-light-primary' : 'text-light-on-surface-variant'
          }`}
        >
          全員
        </span>
      </button>

      {members.map((member) => {
        const active = selectedPeople.includes(member.id);
        return (
          <button
            key={member.id}
            type="button"
            aria-pressed={active}
            onClick={() => onTogglePerson(member.id)}
            className="shrink-0 flex flex-col items-center gap-gutter-xs group focus-visible:outline-none"
          >
            <span
              className={`w-12 h-12 rounded-full overflow-hidden ring-offset-2 ring-offset-light-surface transition-all ${
                active
                  ? 'ring-2 ring-light-primary'
                  : 'border border-light-outline-variant hover:border-light-primary/60'
              }`}
            >
              <SafeImage
                src={member.avatar}
                alt={member.shortName}
                fallbackLabel={member.shortName.slice(0, 1)}
                className="w-full h-full object-cover"
              />
            </span>
            <span
              className={`font-label text-label-md whitespace-nowrap ${
                active ? 'text-light-primary' : 'text-light-on-surface-variant'
              }`}
            >
              {member.shortName}
            </span>
          </button>
        );
      })}
    </nav>
  );
}

const ORDERS: Array<{ id: MomentOrder; label: string }> = [
  { id: 'captured', label: '撮影日順' },
  { id: 'posted', label: '追加した順' },
];

interface TimelineScreenProps {
  pager: MomentPager;
  order: MomentOrder;
  onOrderChange: (order: MomentOrder) => void;
  selectedPeople: MemberId[];
  onClearPeopleFilter: () => void;
  onAddMoment: () => void;
  toastBanner: ToastBanner | null;
  onDismissToast: () => void;
  onOpenMemberAlbum: (memberId: MemberId) => void;
  onOpenLightbox: (moment: MomentItem) => void;
  onOpenComments: (moment: MomentItem) => void;
  onShareMoments: (items: MomentItem[]) => void;
  onSaveMoment: (moment: MomentItem) => void;
  onEditMoment: (moment: MomentItem) => void;
  onDeleteMoments: (items: MomentItem[]) => void;
}

export function TimelineScreen({
  pager,
  order,
  onOrderChange,
  selectedPeople,
  onClearPeopleFilter,
  onAddMoment,
  toastBanner,
  onDismissToast,
  onOpenMemberAlbum,
  onOpenLightbox,
  onOpenComments,
  onShareMoments,
  onSaveMoment,
  onEditMoment,
  onDeleteMoments,
}: TimelineScreenProps) {
  const { byId, canChange } = useFamily();
  const [selectMode, setSelectMode] = useState(false);
  const [chosenIds, setSelectedIds] = useState<string[]>([]);

  const pages = useMomentPages(pager);
  const { moments, total, hasMore } = pages;
  // What was deleted meanwhile is not selected any more.
  const selectedIds = chosenIds.filter((id) => moments.some((m) => m.id === id));
  const everyone = selectedPeople.length === 0;
  const empty = moments.length === 0 && !hasMore;

  // Before the browser paints, so that the list of another choice never flashes up.
  useLayoutEffect(() => {
    pager.show({ people: selectedPeople, order });
  }, [pager, selectedPeople, order]);

  const groupedDays = useMemo(() => groupByDay(moments, order), [moments, order]);

  const toggleSelectMode = () => {
    setSelectMode((prev) => {
      if (prev) setSelectedIds([]);
      return !prev;
    });
  };

  const toggleMomentSelection = (id: string) => {
    setSelectedIds((prev) => {
      if (prev.includes(id)) return prev.filter((item) => item !== id);
      if (selectedIds.length >= 5) return prev;
      return [...prev, id];
    });
  };

  const handleShareSelected = () => {
    const items = moments.filter((m) => selectedIds.includes(m.id));
    if (items.length > 0) onShareMoments(items);
  };

  const selectedItems = moments.filter((m) => selectedIds.includes(m.id));
  const canDeleteSelected = selectedItems.some((m) => canChange(m.authorId));
  const handleDeleteSelected = () => onDeleteMoments(selectedItems);

  const filterNames = selectedPeople.map((p) => byId.get(p)?.shortName).join('・');

  return (
    <div className="flex flex-col gap-gutter-xl animate-surface-enter">
      {/* Live Notification Toast */}
      {toastBanner && (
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
              <span className="font-label text-label-md text-light-inverse-on-surface truncate">
                {toastBanner.title}
              </span>
              <span className="font-body text-body-sm text-light-inverse-on-surface/80 truncate">
                {toastBanner.subtitle}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-xs shrink-0">
            {toastBanner.actionLabel && toastBanner.onAction && (
              <button
                type="button"
                onClick={toastBanner.onAction}
                className="font-label text-label-md text-light-inverse-primary hover:underline px-gutter-xs"
              >
                {toastBanner.actionLabel}
              </button>
            )}
            <button
              type="button"
              onClick={onDismissToast}
              aria-label="通知を閉じる"
              className="inline-flex items-center justify-center w-8 h-8 rounded-full hover:bg-light-inverse-on-surface/15 text-light-inverse-on-surface shrink-0 transition-colors"
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
      )}

      {/* Active Filter Status Bar */}
      {!everyone && (
        <div className="flex items-center justify-between gap-gutter-sm px-gutter-md py-gutter-sm rounded-md bg-light-surface-container-low border border-light-outline-variant">
          <span className="font-body text-body-sm text-light-on-surface-variant">
            {filterNames} の思い出を表示中{(moments.length > 0 || empty) && `（${total}件）`}
          </span>
          <button
            type="button"
            onClick={onClearPeopleFilter}
            className="font-label text-label-md text-light-primary hover:underline whitespace-nowrap"
          >
            すべて表示
          </button>
        </div>
      )}

      {!empty && (
        <div role="group" aria-label="並び順" className="flex items-center gap-gutter-sm">
          {ORDERS.map((option) => (
            <button
              key={option.id}
              type="button"
              aria-pressed={order === option.id}
              onClick={() => onOrderChange(option.id)}
              className={`px-gutter-md py-gutter-xs rounded-full border font-label text-label-md transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                order === option.id
                  ? 'bg-light-primary text-light-on-primary border-light-primary'
                  : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:border-light-primary hover:text-light-primary'
              }`}
            >
              {option.label}
            </button>
          ))}
        </div>
      )}

      {/* Empty State */}
      {empty ? (
        <section className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-xl text-center flex flex-col items-center gap-gutter-md">
          {everyone ? (
            <FamilyPrints arrangement="trio" className="w-60" />
          ) : (
            <div className="w-12 h-12 rounded-full bg-light-surface-container-low text-light-primary flex items-center justify-center">
              <Icon name="photo_library" size={24} />
            </div>
          )}
          <div className="flex flex-col gap-gutter-xs">
            <h2 className="font-headline text-headline-sm text-light-on-surface">
              {everyone
                ? 'まだ思い出がありません'
                : '該当する思い出が見つかりませんでした'}
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant">
              {everyone
                ? '最初の写真や動画を追加しましょう。'
                : 'フィルターを解除して、家族全員のタイムラインを表示してください。'}
            </p>
          </div>
          <button
            type="button"
            onClick={everyone ? onAddMoment : onClearPeopleFilter}
            className="px-gutter-lg py-gutter-xs rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors"
          >
            {everyone ? '思い出を追加' : 'すべて表示'}
          </button>
        </section>
      ) : (
        groupedDays.map((group, groupIdx) => (
          <section
            key={group.key}
            className="flex flex-col gap-gutter-lg"
            aria-labelledby={`day-heading-${group.key}`}
          >
            <div className="flex items-center justify-between gap-gutter-sm">
              <div className="flex items-baseline gap-gutter-sm">
                <h2
                  id={`day-heading-${group.key}`}
                  className="font-headline text-headline-md text-light-on-surface"
                >
                  {group.label}
                </h2>
                <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                  {/* The last day may go on in the next part. */}
                  {[
                    group.subtitle,
                    hasMore && groupIdx === groupedDays.length - 1
                      ? ''
                      : `${group.items.length}件`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </span>
              </div>

              {groupIdx === 0 && (
                <button
                  type="button"
                  aria-pressed={selectMode}
                  onClick={toggleSelectMode}
                  className={`inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border font-label text-label-md transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    selectMode
                      ? 'bg-light-primary text-light-on-primary border-light-primary'
                      : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:border-light-primary hover:text-light-primary'
                  }`}
                >
                  <Icon name="check_circle" size={16} filled={selectMode} />
                  <span>{selectMode ? '完了' : '選択 (1–5)'}</span>
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-gutter-lg">
              {group.items.map((moment) => {
                const isSelected = selectedIds.includes(moment.id);

                return (
                  <article
                    key={moment.id}
                    className={`w-full bg-light-surface-container-lowest border rounded-md p-gutter-md shadow-sm flex flex-col gap-gutter-md transition-colors ${
                      isSelected ? 'border-light-primary' : 'border-light-outline-variant'
                    }`}
                  >
                    <header className="flex items-center justify-between gap-gutter-sm">
                      <div className="flex items-center gap-gutter-sm min-w-0">
                        <SafeImage
                          src={moment.authorAvatar}
                          alt={moment.authorName}
                          fallbackLabel={moment.authorName.slice(0, 1)}
                          className="w-8 h-8 rounded-full object-cover border border-light-outline-variant shrink-0"
                        />
                        <div className="min-w-0">
                          <h3 className="font-title text-title-sm text-light-on-surface truncate">
                            {moment.authorName}
                          </h3>
                          <p className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                            {order === 'posted' && moment.capturedAt !== moment.createdAt
                              ? `${moment.shortDate} ${moment.time} 撮影`
                              : moment.time}
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-gutter-xs shrink-0">
                        {moment.people.slice(0, 2).map((personId) => (
                          <button
                            key={personId}
                            type="button"
                            onClick={() => onOpenMemberAlbum(personId)}
                            className="font-label text-label-md px-gutter-sm py-gutter-xs rounded-full bg-light-surface-container-low text-light-on-surface-variant border border-light-outline-variant hover:border-light-primary hover:text-light-primary transition-colors whitespace-nowrap"
                          >
                            {byId.get(personId)?.shortName}
                          </button>
                        ))}

                        {!selectMode ? (
                          <>
                            <button
                              type="button"
                              onClick={() => onShareMoments([moment])}
                              aria-label="この思い出を共有"
                              className="inline-flex items-center justify-center w-8 h-8 rounded-full bg-light-surface-container-low text-light-on-surface-variant border border-light-outline-variant hover:border-light-primary hover:text-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
                            >
                              <Icon name="ios_share" size={16} />
                            </button>
                            <MomentMenu
                              moment={moment}
                              onSave={() => onSaveMoment(moment)}
                              onEdit={() => onEditMoment(moment)}
                              onDelete={() => onDeleteMoments([moment])}
                              buttonClassName="inline-flex items-center justify-center w-8 h-8 rounded-full bg-light-surface-container-low text-light-on-surface-variant border border-light-outline-variant hover:border-light-primary hover:text-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
                              iconSize={18}
                            />
                          </>
                        ) : (
                          <button
                            type="button"
                            aria-pressed={isSelected}
                            aria-label="共有する思い出を選択"
                            onClick={() => toggleMomentSelection(moment.id)}
                            className={`inline-flex items-center justify-center w-8 h-8 rounded-full border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                              isSelected
                                ? 'bg-light-primary text-light-on-primary border-light-primary'
                                : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant'
                            }`}
                          >
                            <Icon
                              name={isSelected ? 'check_circle' : 'radio_button_unchecked'}
                              size={18}
                              filled={isSelected}
                            />
                          </button>
                        )}
                      </div>
                    </header>

                    <button
                      type="button"
                      onClick={() => {
                        if (selectMode) {
                          toggleMomentSelection(moment.id);
                        } else {
                          onOpenLightbox(moment);
                        }
                      }}
                      aria-label={
                        moment.type === 'video' ? '動画を全画面で開く' : '写真を全画面で開く'
                      }
                      className="relative w-full aspect-[4/3] rounded bg-light-surface-container overflow-hidden block text-left group focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
                    >
                      <SafeImage
                        src={moment.imageUrl}
                        alt={moment.title}
                        className="w-full h-full object-cover transition-transform duration-300 group-hover:scale-[1.02]"
                      />
                      {moment.type === 'video' && (
                        <div className="absolute bottom-gutter-sm right-gutter-sm inline-flex items-center gap-gutter-xs px-gutter-sm py-gutter-xs rounded-full bg-light-inverse-surface text-light-inverse-on-surface">
                          <Icon name="play_arrow" size={16} filled />
                          {moment.duration && (
                            <span className="font-mono text-mono-sm tabular-nums">
                              {moment.duration}
                            </span>
                          )}
                        </div>
                      )}
                    </button>

                    <p className="font-body text-body-md text-light-on-surface text-pretty">
                      {moment.caption}
                    </p>

                    <ReactionButtons
                      momentId={moment.id}
                      onOpenComments={() => onOpenComments(moment)}
                    />
                  </article>
                );
              })}
            </div>
          </section>
        ))
      )}

      <LoadMore pages={pages} onLoadMore={pager.loadMore} />

      {/* Floating Multi-Select Share Bar */}
      {selectMode && selectedIds.length > 0 && (
        <div className="fixed bottom-20 lg:bottom-8 left-1/2 -translate-x-1/2 w-[calc(100%-2rem)] max-w-sm z-30 bg-light-inverse-surface text-light-inverse-on-surface rounded-full px-gutter-lg py-gutter-sm shadow-lg flex items-center justify-between gap-gutter-sm animate-sheet-up">
          <span className="font-label text-label-md tabular-nums whitespace-nowrap">
            {selectedIds.length}/5件を選択中
          </span>
          <div className="flex items-center gap-gutter-sm">
            {canDeleteSelected && (
              <button
                type="button"
                onClick={handleDeleteSelected}
                className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface font-label text-label-md hover:bg-light-inverse-on-surface/25 transition-colors whitespace-nowrap"
              >
                <Icon name="delete" size={16} />
                <span>削除</span>
              </button>
            )}
            <button
              type="button"
              onClick={handleShareSelected}
              className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors whitespace-nowrap"
            >
              <Icon name="ios_share" size={16} />
              <span>共有</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
