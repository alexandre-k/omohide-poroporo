import { useMemo, useState } from 'react';
import { useFamily } from '../family';
import type { MemberId, MomentItem, ToastBanner } from '../types';
import { FamilyPrints } from './FamilyPrints';
import { Icon } from './Icon';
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

interface TimelineScreenProps {
  moments: MomentItem[];
  selectedPeople: MemberId[];
  onClearPeopleFilter: () => void;
  onAddMoment: () => void;
  toastBanner: ToastBanner | null;
  onDismissToast: () => void;
  onOpenMemberAlbum: (memberId: MemberId) => void;
  onOpenLightbox: (items: MomentItem[], index: number) => void;
  onOpenComments: (items: MomentItem[], index: number) => void;
  onShareMoments: (items: MomentItem[]) => void;
  onSaveMoment: (moment: MomentItem) => void;
  onEditMoment: (moment: MomentItem) => void;
  onDeleteMoments: (items: MomentItem[]) => void;
}

export function TimelineScreen({
  moments,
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
  // What was deleted meanwhile is not selected any more.
  const selectedIds = chosenIds.filter((id) => moments.some((m) => m.id === id));

  const filteredMoments = useMemo(() => {
    if (selectedPeople.length === 0) return moments;
    return moments.filter((m) =>
      selectedPeople.some((personId) => m.people.includes(personId)),
    );
  }, [moments, selectedPeople]);

  const groupedDays = useMemo(() => {
    const groups: Array<{ key: string; label: string; subtitle: string; items: MomentItem[] }> =
      [];
    for (const item of filteredMoments) {
      let existing = groups.find((g) => g.key === item.dayGroup);
      if (!existing) {
        existing = {
          key: item.dayGroup,
          label: item.dayGroup,
          subtitle: item.daySubtitle,
          items: [],
        };
        groups.push(existing);
      }
      existing.items.push(item);
    }
    return groups;
  }, [filteredMoments]);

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
    const items = filteredMoments.filter((m) => selectedIds.includes(m.id));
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
      {selectedPeople.length > 0 && (
        <div className="flex items-center justify-between gap-gutter-sm px-gutter-md py-gutter-sm rounded-md bg-light-surface-container-low border border-light-outline-variant">
          <span className="font-body text-body-sm text-light-on-surface-variant">
            {filterNames} の思い出を表示中（{filteredMoments.length}件）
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

      {/* Empty State */}
      {groupedDays.length === 0 ? (
        <section className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-xl text-center flex flex-col items-center gap-gutter-md">
          {moments.length === 0 ? (
            <FamilyPrints arrangement="trio" className="w-60" />
          ) : (
            <div className="w-12 h-12 rounded-full bg-light-surface-container-low text-light-primary flex items-center justify-center">
              <Icon name="photo_library" size={24} />
            </div>
          )}
          <div className="flex flex-col gap-gutter-xs">
            <h2 className="font-headline text-headline-sm text-light-on-surface">
              {moments.length === 0
                ? 'まだ思い出がありません'
                : '該当する思い出が見つかりませんでした'}
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant">
              {moments.length === 0
                ? '最初の写真や動画を追加しましょう。'
                : 'フィルターを解除して、家族全員のタイムラインを表示してください。'}
            </p>
          </div>
          <button
            type="button"
            onClick={moments.length === 0 ? onAddMoment : onClearPeopleFilter}
            className="px-gutter-lg py-gutter-xs rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors"
          >
            {moments.length === 0 ? '思い出を追加' : 'すべて表示'}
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
                  {group.subtitle !== group.label
                    ? `${group.subtitle} · ${group.items.length}件`
                    : `${group.items.length}件`}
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
                const flatIndex = filteredMoments.findIndex((m) => m.id === moment.id);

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
                            {moment.time}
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
                          onOpenLightbox(filteredMoments, flatIndex);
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
                      onOpenComments={() => onOpenComments(filteredMoments, flatIndex)}
                    />
                  </article>
                );
              })}
            </div>
          </section>
        ))
      )}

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
