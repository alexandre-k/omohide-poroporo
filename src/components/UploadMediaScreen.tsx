import { useCallback, useMemo, useRef, useState } from 'react';
import { useFamily } from '../family';
import type { MemberId } from '../types';
import { countLabel, notificationLabel, sendProgress } from '../upload/labels';
import { MAX_BATCH, type UploadItem, type UploadQueue } from '../upload/queue';
import { useQueueState } from '../upload/useUploadQueue';
import { FamilyPrints } from './FamilyPrints';
import { Icon } from './Icon';
import { PersonChip } from './PersonChip';
import { SkippedFiles } from './SkippedFiles';
import { UploadItemSheet } from './UploadItemSheet';
import { UploadTile } from './UploadTile';

interface UploadMediaScreenProps {
  queue: UploadQueue;
  activeSubscriberCount: number;
  onViewTimeline: () => void;
}

const textButton =
  'inline-flex items-center gap-gutter-xs h-11 px-gutter-md rounded-full font-label text-label-md whitespace-nowrap transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';

export function UploadMediaScreen({
  queue,
  activeSubscriberCount,
  onViewTimeline,
}: UploadMediaScreenProps) {
  const { name: familyName, members, byId } = useFamily();
  const { items, caption, notify, posting, postedCount, pickNotice, skipped, result } =
    useQueueState(queue);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [taggingId, setTaggingId] = useState<MemberId | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);

  const single = items.length === 1;
  const tagging = (!single && !posting && taggingId && byId.get(taggingId)) || null;
  const openItem = posting ? undefined : items.find((i) => i.id === openId);
  const failed = items.filter((i) => i.status === 'failed');
  const untagged = items.filter((i) => i.people.length === 0).length;
  const progress = sendProgress(items);

  const counts = useMemo(() => {
    const byPerson = new Map<MemberId, number>();
    for (const id of items.flatMap((i) => i.people)) {
      byPerson.set(id, (byPerson.get(id) ?? 0) + 1);
    }
    return byPerson;
  }, [items]);
  // The same list as long as the tags are the same, so that a tile is drawn again only when it
  // changed.
  const peopleOf = useMemo(() => {
    const lists = new Map<string, typeof members>();
    return (ids: MemberId[]) => {
      const key = ids.join('/');
      const known = lists.get(key) ?? members.filter((m) => ids.includes(m.id));
      lists.set(key, known);
      return known;
    };
  }, [members]);

  const handleFilePick = (e: React.ChangeEvent<HTMLInputElement>) => {
    queue.add(Array.from(e.target.files ?? []));
    e.target.value = '';
  };

  const handlePerson = (id: MemberId) => {
    if (single) queue.tag([items[0].id], id, !items[0].people.includes(id));
    else setTaggingId((prev) => (prev === id ? null : id));
  };

  const handleTile = useCallback(
    (item: UploadItem) => {
      if (posting) return;
      if (tagging) queue.tag([item.id], tagging.id, !item.people.includes(tagging.id));
      else setOpenId(item.id);
    },
    [queue, posting, tagging],
  );

  const allTagged = tagging !== null && counts.get(tagging.id) === items.length;
  const total = countLabel(
    items.filter((i) => i.type === 'photo').length,
    items.filter((i) => i.type === 'video').length,
  );

  return (
    <div className="flex flex-col gap-gutter-xl animate-surface-enter">
      {result && (
        <div
          role="status"
          aria-live="polite"
          className="w-full flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md rounded-lg bg-light-inverse-surface text-light-inverse-on-surface shadow-md"
        >
          <div className="flex items-center gap-gutter-sm min-w-0">
            <Icon name="check_circle" size={20} filled className="text-light-inverse-primary" />
            <div className="flex flex-col min-w-0">
              <span className="font-label text-label-md text-light-inverse-on-surface">
                {countLabel(result.photos, result.videos)}を投稿しました
              </span>
              <span className="font-body text-body-sm text-light-inverse-on-surface/80">
                {notificationLabel(result, activeSubscriberCount)}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-sm shrink-0">
            <button
              type="button"
              onClick={onViewTimeline}
              className="font-label text-label-md tap text-light-inverse-primary hover:underline whitespace-nowrap"
            >
              見る
            </button>
            <button
              type="button"
              onClick={() => queue.dismissResult()}
              aria-label="通知を閉じる"
              className="tap inline-flex items-center justify-center w-8 h-8 rounded-full hover:bg-light-inverse-on-surface/15 text-light-inverse-on-surface shrink-0 transition-colors"
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
      )}

      <section className="flex flex-col gap-gutter-xs" aria-labelledby="upload-heading">
        <h2 id="upload-heading" className="font-headline text-headline-md text-light-on-surface">
          思い出を追加
        </h2>
        <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
          {items.length === 0
            ? `${familyName}のみんなに見せたい動画や写真を選びましょう。まとめて${MAX_BATCH}件まで選べます。`
            : '選んだものは、すぐに送り始めます。その間に、写っている人を選びましょう。'}
        </p>
      </section>

      <input
        ref={fileInputRef}
        type="file"
        accept="image/*,video/*"
        multiple
        className="hidden"
        onChange={handleFilePick}
      />

      {pickNotice && (
        <p
          role="status"
          className="rounded-md bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-gutter-sm font-body text-body-md text-light-on-surface text-pretty"
        >
          {pickNotice}
        </p>
      )}

      {skipped.length > 0 && !posting && <SkippedFiles queue={queue} skipped={skipped} />}

      {items.length === 0 ? (
        <button
          type="button"
          onClick={() => fileInputRef.current?.click()}
          className="group w-full py-section rounded-lg bg-light-surface-container-lowest shadow-sm flex flex-col items-center justify-center gap-gutter-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          <FamilyPrints arrangement="trio" className="w-60" />
          <span className="inline-flex items-center gap-gutter-sm h-14 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-[17px] font-bold group-hover:bg-light-primary-container transition-colors">
            <Icon name="add_photo_alternate" size={24} />
            動画や写真を選ぶ
          </span>
        </button>
      ) : (
        <>
          <section
            className="flex flex-col gap-gutter-md"
            aria-label="全部に共通のコメントと通知"
          >
            <label className="flex flex-col gap-gutter-sm">
              <span className="font-title text-title-md text-light-on-surface">
                コメント{!single && '（全部に共通）'}
              </span>
              <textarea
                rows={2}
                value={caption}
                disabled={posting}
                onChange={(e) => queue.setCaption(e.target.value)}
                placeholder="この日のメモを入力..."
                className="w-full rounded-md bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-gutter-sm font-body text-[16px] leading-6 text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary disabled:opacity-60"
              />
            </label>
            <div className="flex items-center justify-between gap-gutter-md">
              <span className="flex items-center gap-gutter-sm font-body text-body-md text-light-on-surface">
                <Icon
                  name="notifications_active"
                  size={20}
                  filled={notify}
                  className={notify ? 'text-light-primary' : 'text-light-outline'}
                />
                家族に1回だけ知らせる
              </span>
              <button
                type="button"
                role="switch"
                aria-checked={notify}
                aria-label="家族に1回だけ知らせる"
                disabled={posting}
                onClick={() => queue.setNotify(!notify)}
                className={`tap w-12 h-7 rounded-full p-gutter-xs flex items-center transition-colors shrink-0 disabled:opacity-60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                  notify
                    ? 'bg-light-primary justify-end'
                    : 'bg-light-outline-variant justify-start'
                }`}
              >
                <span className="w-5 h-5 rounded-full bg-light-on-primary block" />
              </button>
            </div>
          </section>

          <section className="flex flex-col gap-gutter-sm" aria-labelledby="tag-heading">
            <div className="flex items-center justify-between gap-gutter-sm">
              <h3 id="tag-heading" className="font-title text-title-md text-light-on-surface">
                写っている家族
              </h3>
              {!posting && (
                <div className="flex items-center">
                  <button
                    type="button"
                    onClick={() => queue.clear()}
                    className={`${textButton} text-light-on-surface-variant hover:text-light-error`}
                  >
                    すべてやめる
                  </button>
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    className={`${textButton} bg-light-surface-container-low border border-light-outline-variant text-light-primary hover:border-light-primary`}
                  >
                    <Icon name="add_photo_alternate" size={16} />
                    さらに選ぶ
                  </button>
                </div>
              )}
            </div>

            {!posting && (
              <div className="sticky top-[69px] lg:top-0 z-20 -mx-page-margin px-page-margin py-gutter-sm bg-light-surface/95 backdrop-blur-sm flex flex-col gap-gutter-sm">
                <div
                  role="group"
                  aria-label={single ? '写っている家族' : 'タグを付ける家族'}
                  className={`flex gap-gutter-sm ${
                    single ? 'flex-wrap' : 'overflow-x-auto no-scrollbar lg:flex-wrap'
                  }`}
                >
                  {members.map((member) => (
                    <PersonChip
                      key={member.id}
                      member={member}
                      active={
                        single ? items[0].people.includes(member.id) : taggingId === member.id
                      }
                      count={single ? undefined : counts.get(member.id)}
                      onClick={() => handlePerson(member.id)}
                    />
                  ))}
                </div>
                {!single && (
                  <div className="min-h-8 flex items-center justify-between gap-gutter-sm">
                    <p
                      aria-live="polite"
                      className="font-body text-body-sm text-light-on-surface-variant text-pretty"
                    >
                      {tagging
                        ? `${tagging.shortName}が写っているものを、全部タップしてください。`
                        : '名前を選んでから、その人が写っているものをタップします。'}
                    </p>
                    {tagging && (
                      <button
                        type="button"
                        onClick={() =>
                          queue.tag(
                            items.map((i) => i.id),
                            tagging.id,
                            !allTagged,
                          )
                        }
                        className={`${textButton} shrink-0 border border-light-primary text-light-primary hover:bg-light-surface-container-low`}
                      >
                        {allTagged ? '全部はずす' : '全部に付ける'}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}

            <div
              className={
                single
                  ? 'w-full max-w-xl'
                  : 'grid grid-cols-3 sm:grid-cols-4 lg:grid-cols-6 gap-1.5'
              }
            >
              {items.map((item, index) => (
                <UploadTile
                  key={item.id}
                  item={item}
                  position={index + 1}
                  people={peopleOf(item.people)}
                  tagging={tagging}
                  large={single}
                  onTap={handleTile}
                />
              ))}
            </div>
            {untagged > 0 && (
              <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                「だれ？」のままの{untagged}件は、あなたのアルバムに入ります。
              </p>
            )}
          </section>

          <section
            aria-label="投稿"
            className="sticky bottom-[69px] lg:bottom-0 z-20 -mx-page-margin px-page-margin py-gutter-md bg-light-surface border-t border-light-outline-variant flex flex-col gap-gutter-sm"
          >
            {failed.length > 0 && !posting && (
              <div role="alert" className="flex items-center justify-between gap-gutter-sm">
                <p className="font-body text-body-sm text-light-error text-pretty">
                  {failed.length}件を送れませんでした。{failed[0].error}
                </p>
                <button
                  type="button"
                  onClick={() => queue.retry()}
                  className={`${textButton} shrink-0 border border-light-error text-light-error`}
                >
                  もう一度送る
                </button>
              </div>
            )}

            {progress ? (
              <div className="flex flex-col gap-gutter-xs">
                <p
                  role="status"
                  className="font-body text-body-sm text-light-on-surface-variant tabular-nums"
                >
                  {progress.label}
                </p>
                <div className="w-full bg-light-surface-container rounded-full h-2 overflow-hidden">
                  <div
                    className={`bg-light-primary h-full transition-all duration-200 ${
                      progress.waiting ? 'animate-pulse' : ''
                    }`}
                    style={{ width: `${progress.percent}%` }}
                  />
                </div>
                <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                  {posting
                    ? '終わるまで、アルバムを開いたままにしてください。'
                    : '送り終わる前でも投稿できます。'}
                </p>
              </div>
            ) : (
              failed.length === 0 &&
              !posting && (
                <p
                  role="status"
                  className="flex items-center gap-gutter-xs font-body text-body-sm text-light-on-surface-variant"
                >
                  <Icon name="check" size={16} className="text-light-primary" />
                  すべて送り終わりました。あとは投稿するだけです。
                </p>
              )
            )}

            {posting ? (
              <div className="flex items-center justify-between gap-gutter-md">
                <p
                  role="status"
                  className="font-label text-label-lg text-light-on-surface tabular-nums"
                >
                  投稿しています… {postedCount} / {postedCount + items.length}件
                </p>
                <button
                  type="button"
                  onClick={() => queue.stopPosting()}
                  className={`${textButton} border border-light-outline-variant text-light-on-surface-variant hover:border-light-primary`}
                >
                  残りをやめる
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setTaggingId(null);
                  setOpenId(null);
                  queue.post();
                }}
                className="w-full inline-flex items-center justify-center gap-gutter-sm h-14 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-[17px] font-bold hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
              >
                <Icon name="publish" size={22} />
                <span>{total}を投稿</span>
              </button>
            )}
          </section>
        </>
      )}

      {openItem && (
        <UploadItemSheet
          queue={queue}
          items={items}
          item={openItem}
          sharedCaption={caption}
          onOpen={setOpenId}
          onClose={() => setOpenId(null)}
        />
      )}
    </div>
  );
}
