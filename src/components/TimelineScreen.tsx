import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api } from '../api/client';
import { useFamily } from '../family';
import type { MemberId, MomentItem, ToastBanner } from '../types';
import { formatMomentDates, groupByDay } from '../utils/dates';
import { nearestDay, type MomentOrder, type MomentPager } from '../utils/momentPages';
import {
  inOrder,
  isNarrowed,
  narrow,
  toQuery,
  WHOLE_TIMELINE,
  type TimelineView,
} from '../utils/timelineView';
import { useMomentPages } from '../utils/useMomentPages';
import { FamilyPrints } from './FamilyPrints';
import { Icon } from './Icon';
import { LoadMore } from './LoadMore';
import { MomentMenu } from './MomentMenu';
import { ReactionButtons } from './ReactionButtons';
import { SafeImage } from './SafeImage';
import { TimelineSearch } from './TimelineSearch';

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
      // To the edges of the phone, where the row goes on. The room keeps the ring of the first one whole.
      className="flex items-center gap-gutter-md overflow-x-auto no-scrollbar py-gutter-xs -mx-page-margin px-page-margin lg:-mx-gutter-xs lg:px-gutter-xs"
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

const FOCUS =
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';
const PILL = `inline-flex items-center justify-center gap-gutter-xs h-11 px-gutter-lg rounded-full border font-label text-label-md transition-colors whitespace-nowrap ${FOCUS}`;
const PILL_ON = 'bg-light-primary text-light-on-primary border-light-primary';
const PILL_OFF =
  'bg-light-surface-container-lowest text-light-primary border-light-outline-variant hover:border-light-primary';
/** The buttons at the top right of a card: only the icon, so that the photo comes first. */
const CARD_BUTTON = `shrink-0 inline-flex items-center justify-center w-11 h-11 rounded-full text-light-on-surface-variant hover:bg-light-surface-container-low hover:text-light-primary transition-colors ${FOCUS}`;
const NOTE =
  'flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md rounded-md bg-light-surface-container font-body text-body-sm text-light-on-surface';
const NOTE_BUTTON = `tap font-label text-label-md font-semibold text-light-primary hover:underline whitespace-nowrap rounded-full ${FOCUS}`;

const ORDERS: Array<{ id: MomentOrder; label: string }> = [
  { id: 'captured', label: '撮影日順' },
  { id: 'posted', label: '追加した順' },
];

const dayLabel = (day: Date) => formatMomentDates(day.getTime() / 1000).shortDate;

/** Keeps the photo in view where it is when newer ones are put on top of the list. */
function useKeepPlace(moments: MomentItem[]) {
  const last = useRef<{ firstId?: string; height: number }>({ height: 0 });
  useLayoutEffect(() => {
    const firstId = moments[0]?.id;
    const height = document.documentElement.scrollHeight;
    const before = last.current;
    last.current = { firstId, height };
    if (!before.firstId || before.firstId === firstId) return;
    if (moments.some((m) => m.id === before.firstId)) window.scrollBy(0, height - before.height);
  });
}

interface TimelineScreenProps {
  pager: MomentPager;
  view: TimelineView;
  onViewChange: (view: TimelineView) => void;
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
  view,
  onViewChange,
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
  const { moments, total, hasMore, newer } = pages;
  // What was deleted meanwhile is not selected any more.
  const selectedIds = chosenIds.filter((id) => moments.some((m) => m.id === id));
  const { people, text, order, jump } = view;
  const everything = !isNarrowed(view);
  const empty = moments.length === 0 && !hasMore && newer === 0;
  const [searching, setSearching] = useState(false);
  useKeepPlace(moments);

  // Before the browser paints, so that the list of another choice never flashes up.
  useLayoutEffect(() => {
    pager.show(toQuery(view));
  }, [pager, view]);

  const goToDay = async (day: Date) => {
    const from = inOrder(view, 'captured');
    const shown = await nearestDay(api.getMomentPage, toQuery(from), day);
    if (!shown) return false;
    const missed = shown.getTime() === day.getTime() ? undefined : day;
    onViewChange({ ...from, jump: { shown, missed } });
    setSearching(false);
    return true;
  };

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

  const filterNames = people.map((p) => byId.get(p)?.shortName).join('・');

  return (
    // `useKeepPlace` does what some browsers do by themselves with overflow-anchor.
    <div className="flex flex-col gap-gutter-xl animate-surface-enter [overflow-anchor:none]">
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
              <span className="font-label text-label-md text-light-inverse-on-surface">
                {toastBanner.title}
              </span>
              <span className="font-body text-body-sm text-light-inverse-on-surface/80">
                {toastBanner.subtitle}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-xs shrink-0">
            {toastBanner.actionLabel && toastBanner.onAction && (
              <button
                type="button"
                onClick={toastBanner.onAction}
                className="tap font-label text-label-md text-light-inverse-primary hover:underline px-gutter-xs"
              >
                {toastBanner.actionLabel}
              </button>
            )}
            <button
              type="button"
              onClick={onDismissToast}
              aria-label="通知を閉じる"
              className="tap inline-flex items-center justify-center w-8 h-8 rounded-full hover:bg-light-inverse-on-surface/15 text-light-inverse-on-surface shrink-0 transition-colors"
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
      )}

      {/* Active Filter Status Bar */}
      {!everything && (
        <div className={NOTE}>
          <span>
            {filterNames && `${filterNames} の`}
            {text ? `「${text}」の検索結果` : '思い出を表示中'}
            {(moments.length > 0 || empty) && `（${total}件）`}
          </span>
          <button
            type="button"
            onClick={() => onViewChange(inOrder(WHOLE_TIMELINE, order))}
            className={NOTE_BUTTON}
          >
            すべて表示
          </button>
        </div>
      )}

      {!(empty && everything) && (
        <div className="-mb-gutter-md flex flex-wrap items-center justify-between gap-gutter-sm">
          <div
            role="group"
            aria-label="並び順"
            className="inline-flex items-center h-11 p-gutter-xs rounded-full bg-light-surface-container"
          >
            {ORDERS.map((option) => (
              <button
                key={option.id}
                type="button"
                aria-pressed={order === option.id}
                onClick={() => onViewChange(inOrder(view, option.id))}
                className={`tap h-full px-gutter-md rounded-full font-label text-label-md transition-colors whitespace-nowrap ${FOCUS} ${
                  order === option.id
                    ? 'bg-light-surface-container-lowest text-light-primary shadow-sm'
                    : 'text-light-on-surface-variant hover:text-light-primary'
                }`}
              >
                {option.label}
              </button>
            ))}
          </div>
          <button
            type="button"
            aria-expanded={searching}
            onClick={() => setSearching((prev) => !prev)}
            className={`${PILL} ${searching ? PILL_ON : PILL_OFF}`}
          >
            <Icon name="search" size={20} />
            <span>さがす</span>
          </button>
        </div>
      )}

      {searching && (
        <TimelineSearch
          text={text}
          onSearch={(words) => {
            onViewChange(narrow(view, { text: words }));
            setSearching(false);
          }}
          onGoToDay={goToDay}
        />
      )}

      {jump && (
        <div
          role="status"
          className={NOTE}
        >
          <span>
            {jump.missed
              ? `${dayLabel(jump.missed)}の思い出はありません。いちばん近い日（${dayLabel(jump.shown)}）から表示しています。`
              : `${dayLabel(jump.shown)}以前の思い出を表示しています。`}
          </span>
          <button
            type="button"
            onClick={() => onViewChange({ ...view, jump: null })}
            className={NOTE_BUTTON}
          >
            最新に戻る
          </button>
        </div>
      )}

      {newer > 0 && (
        <button
          type="button"
          onClick={pager.loadNewer}
          disabled={pages.newerStatus === 'loading'}
          className={`self-center ${PILL} ${PILL_OFF}`}
        >
          {pages.newerStatus === 'loading'
            ? '読み込み中...'
            : pages.newerStatus === 'failed'
              ? '読み込めませんでした。もう一度読み込む'
              : `これより新しい思い出を見る（${newer}件）`}
        </button>
      )}

      {/* Empty State */}
      {empty ? (
        <section className="bg-light-surface-container-lowest rounded-lg px-gutter-xl py-section text-center flex flex-col items-center gap-gutter-lg shadow-sm">
          {everything ? (
            <FamilyPrints arrangement="trio" className="w-60" />
          ) : (
            <div className="w-12 h-12 rounded-full bg-light-surface-container-low text-light-primary flex items-center justify-center">
              <Icon name="photo_library" size={24} />
            </div>
          )}
          <div className="flex flex-col gap-gutter-xs">
            <h2 className="font-headline text-headline-sm text-light-on-surface">
              {everything
                ? 'まだ思い出がありません'
                : '該当する思い出が見つかりませんでした'}
            </h2>
            <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
              {everything
                ? '最初の写真や動画を追加しましょう。'
                : text
                  ? '別の言葉でさがすか、すべての思い出を表示してください。'
                  : '「すべて表示」を押すと、家族全員の思い出に戻ります。'}
            </p>
          </div>
          <button
            type="button"
            onClick={
              everything ? onAddMoment : () => onViewChange(inOrder(WHOLE_TIMELINE, order))
            }
            className={`h-12 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors ${FOCUS} focus-visible:ring-offset-2`}
          >
            {everything ? '思い出を追加' : 'すべて表示'}
          </button>
        </section>
      ) : (
        groupedDays.map((group, groupIdx) => (
          <section
            key={group.key}
            className="flex flex-col gap-gutter-xs"
            aria-labelledby={`day-heading-${group.key}`}
          >
            <div className="min-h-11 flex items-center justify-between gap-gutter-sm">
              <div className="flex items-baseline gap-gutter-sm">
                <h2
                  id={`day-heading-${group.key}`}
                  className="font-headline text-headline-md text-light-on-surface"
                >
                  {group.label}
                </h2>
                <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                  {/* The first and the last day may go on in the next part. */}
                  {[
                    group.subtitle,
                    (hasMore && groupIdx === groupedDays.length - 1) ||
                    (newer > 0 && groupIdx === 0)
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
                  className={
                    selectMode
                      ? `${PILL} ${PILL_ON}`
                      : `inline-flex items-center gap-gutter-xs h-11 px-gutter-md -mr-gutter-md rounded-full font-label text-label-md text-light-primary hover:bg-light-surface-container-low transition-colors whitespace-nowrap ${FOCUS}`
                  }
                >
                  <Icon name="check_circle" size={20} filled={selectMode} />
                  <span>{selectMode ? '完了' : '選択'}</span>
                </button>
              )}
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-gutter-lg">
              {group.items.map((moment) => {
                const isSelected = selectedIds.includes(moment.id);

                return (
                  <article
                    key={moment.id}
                    className={`w-full bg-light-surface-container-lowest border rounded-lg shadow-sm flex flex-col transition-colors ${
                      isSelected ? 'border-light-primary' : 'border-light-outline-variant'
                    }`}
                  >
                    <header className="flex items-center justify-between gap-gutter-sm pl-gutter-md pr-gutter-xs py-gutter-sm">
                      <div className="flex items-center gap-gutter-sm shrink-0 max-w-[55%]">
                        <SafeImage
                          src={moment.authorAvatar}
                          alt={moment.authorName}
                          fallbackLabel={moment.authorName.slice(0, 1)}
                          className="w-9 h-9 rounded-full object-cover shrink-0"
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

                      <div className="flex-1 min-w-0 flex items-center justify-end">
                        {/* A name that has no room beside the others is left out whole. */}
                        <div className="flex-1 min-w-0 h-11 flex flex-wrap justify-end overflow-hidden">
                          {moment.people.slice(0, 2).map((personId) => (
                            <button
                              key={personId}
                              type="button"
                              onClick={() => onOpenMemberAlbum(personId)}
                              className={`h-11 pl-gutter-xs inline-flex items-center max-w-full font-label text-label-md text-light-on-surface-variant hover:text-light-primary transition-colors ${FOCUS} focus-visible:ring-inset rounded-full`}
                            >
                              <span className="px-gutter-sm py-gutter-xs rounded-full bg-light-surface-container truncate">
                                {byId.get(personId)?.shortName}
                              </span>
                            </button>
                          ))}
                        </div>

                        {!selectMode ? (
                          <>
                            <button
                              type="button"
                              onClick={() => onShareMoments([moment])}
                              aria-label="この思い出を共有"
                              className={CARD_BUTTON}
                            >
                              <Icon name="ios_share" size={20} />
                            </button>
                            <MomentMenu
                              moment={moment}
                              onSave={() => onSaveMoment(moment)}
                              onEdit={() => onEditMoment(moment)}
                              onDelete={() => onDeleteMoments([moment])}
                              buttonClassName={`${CARD_BUTTON} -ml-gutter-sm`}
                              iconSize={22}
                            />
                          </>
                        ) : (
                          <button
                            type="button"
                            aria-pressed={isSelected}
                            aria-label="共有する思い出を選択"
                            onClick={() => toggleMomentSelection(moment.id)}
                            className={`shrink-0 inline-flex items-center justify-center w-11 h-11 rounded-full transition-colors ${FOCUS} ${
                              isSelected ? 'text-light-primary' : 'text-light-outline'
                            }`}
                          >
                            <Icon
                              name={isSelected ? 'check_circle' : 'radio_button_unchecked'}
                              size={28}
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
                      className={`relative w-full aspect-[4/3] bg-light-surface-container overflow-hidden block text-left group ${FOCUS}`}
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

                    {moment.caption && (
                      <p className="px-gutter-lg pt-gutter-md font-body text-body-md text-light-on-surface text-pretty">
                        {moment.caption}
                      </p>
                    )}

                    <div className="px-gutter-lg py-gutter-xs">
                      <ReactionButtons
                        momentId={moment.id}
                        onOpenComments={() => onOpenComments(moment)}
                      />
                    </div>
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
        <div className="fixed bottom-20 lg:bottom-8 left-1/2 -translate-x-1/2 w-[calc(100%-2rem)] max-w-sm z-30 bg-light-inverse-surface text-light-inverse-on-surface rounded-full pl-gutter-xl pr-gutter-sm py-gutter-sm shadow-lg flex items-center justify-between gap-gutter-sm animate-sheet-up">
          <span className="font-label text-label-md tabular-nums whitespace-nowrap">
            {selectedIds.length}/5件を選択中
          </span>
          <div className="flex items-center gap-gutter-sm">
            {canDeleteSelected && (
              <button
                type="button"
                onClick={handleDeleteSelected}
                className="inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full bg-light-inverse-on-surface/15 text-light-inverse-on-surface font-label text-label-md hover:bg-light-inverse-on-surface/25 transition-colors whitespace-nowrap"
              >
                <Icon name="delete" size={18} />
                <span>削除</span>
              </button>
            )}
            <button
              type="button"
              onClick={handleShareSelected}
              className="inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors whitespace-nowrap"
            >
              <Icon name="ios_share" size={18} />
              <span>共有</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
