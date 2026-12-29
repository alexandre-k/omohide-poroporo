import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { NO_PREVIEW } from '../components/PreviewNote';
import { SafeImage } from '../components/SafeImage';
import { useFamily } from '../family';
import type { MemberId, MomentItem } from '../types';
import { browserTools, keepScreenOn, loadAlbum } from './browserTools';
import {
  MOST_IN_A_BOOK,
  captionOf,
  firstChoice,
  firstCover,
  firstYear,
  momentsOfYear,
  monthName,
  yearOf,
} from './choose';
import { pagesOfBook, planSlots } from './layout';
import { makeBook, type MadeBook } from './makeBook';
import { SceneSheet } from './SceneSheet';

type Step =
  | { name: 'loading' }
  | { name: 'unreachable' }
  | { name: 'choosing'; failed?: boolean }
  | { name: 'making'; done: number; total: number }
  | { name: 'done'; book: MadeBook; file: File; url: string };

const primaryButton =
  'inline-flex items-center justify-center gap-gutter-xs min-h-12 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:ring-light-primary';
const quietButton =
  'inline-flex items-center justify-center gap-gutter-xs min-h-12 px-gutter-xl rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant font-label text-label-lg hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';
const chip = (active: boolean) =>
  `h-11 px-gutter-lg rounded-full border font-label text-label-md whitespace-nowrap transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
    active
      ? 'bg-light-primary text-light-on-primary border-light-primary'
      : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:border-light-primary'
  }`;
const noteText = 'font-body text-body-sm text-light-on-surface-variant text-pretty';

export function YearBookDialog({ onClose }: { onClose: () => void }) {
  const { name: familyName, members, byId } = useFamily();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [step, setStep] = useState<Step>({ name: 'loading' });
  const [album, setAlbum] = useState<MomentItem[]>([]);
  const [year, setYear] = useState<number>();
  const [people, setPeople] = useState<MemberId[]>([]);
  /** Null until someone changes the first choice. */
  const [ownChoice, setOwnChoice] = useState<ReadonlySet<string> | null>(null);
  const [ownTitle, setOwnTitle] = useState<string | null>(null);
  const [ownCover, setOwnCover] = useState<string | null>(null);
  const [picks, setPicks] = useState<ReadonlyMap<string, number>>(new Map());
  const [editing, setEditing] = useState<MomentItem | null>(null);
  const making = useRef<AbortController | null>(null);

  useLayoutEffect(() => {
    const dialog = dialogRef.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);

  const load = async (signal: AbortSignal) => {
    setStep({ name: 'loading' });
    try {
      const loaded = await loadAlbum(signal);
      setAlbum(loaded);
      setYear(firstYear([...new Set(loaded.map(yearOf))], new Date()));
      setStep({ name: 'choosing' });
    } catch {
      if (!signal.aborted) setStep({ name: 'unreachable' });
    }
  };
  useEffect(() => {
    const leaving = new AbortController();
    void load(leaving.signal);
    return () => {
      leaving.abort();
      making.current?.abort();
    };
  }, []);

  const url = step.name === 'done' ? step.url : null;
  useEffect(() => () => void (url && URL.revokeObjectURL(url)), [url]);

  const years = useMemo(() => [...new Set(album.map(yearOf))].sort((a, b) => b - a), [album]);
  const moments = useMemo(
    () => (year === undefined ? [] : momentsOfYear(album, year, people)),
    [album, year, people],
  );
  const suggested = useMemo(() => firstChoice(moments), [moments]);
  const choice = ownChoice ?? suggested;
  const chosen = moments.filter((m) => choice.has(m.id));
  const cover = chosen.find((m) => m.id === ownCover) ?? firstCover(chosen);
  const title = ownTitle ?? `${year}年のおもいで`;
  const pages = pagesOfBook(planSlots(chosen.map(monthName)));
  const isFull = chosen.length >= MOST_IN_A_BOOK;
  const months = [...new Set(moments.map(monthName))];

  const startOver = () => {
    setOwnChoice(null);
    setOwnCover(null);
  };
  const toggle = (moment: MomentItem) => {
    if (!choice.has(moment.id) && isFull) return;
    const next = new Set(choice);
    if (!next.delete(moment.id)) next.add(moment.id);
    setOwnChoice(next);
  };

  const make = async () => {
    if (!cover) return;
    const controller = new AbortController();
    making.current = controller;
    const { signal } = controller;
    setStep({ name: 'making', done: 0, total: chosen.length });
    const letScreenSleep = await keepScreenOn();
    try {
      const name = title.trim() || `${year}年のおもいで`;
      const book = await makeBook(
        {
          title: name,
          familyName,
          moments: chosen,
          coverId: cover.id,
          picks,
          namesOf: (m) => m.people.flatMap((id) => byId.get(id)?.shortName ?? []),
          madeOn: new Date(),
        },
        await browserTools(signal),
        { signal, onProgress: (done) => setStep({ name: 'making', done, total: chosen.length }) },
      );
      const file = new File([book.pdf], `${name.replace(/[\\/:*?"<>|]/g, ' ')}.pdf`, {
        type: 'application/pdf',
      });
      setStep({ name: 'done', book, file, url: URL.createObjectURL(file) });
    } catch {
      setStep({ name: 'choosing', failed: !signal.aborted });
    } finally {
      letScreenSleep();
      making.current = null;
    }
  };

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="year-book-title"
      onCancel={(e) => {
        // Escape closes what is on top, and never a book that is being made.
        if (e.target !== e.currentTarget) return;
        if (step.name === 'making' || editing) e.preventDefault();
        setEditing(null);
      }}
      onClose={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 w-full h-full max-w-none max-h-none bg-light-surface text-light-on-surface"
    >
      <div inert={editing !== null} className="h-full flex flex-col">
        <header className="border-b border-light-outline-variant">
          <div className="max-w-3xl mx-auto px-page-margin py-gutter-md flex items-center gap-gutter-sm">
            {step.name !== 'making' && (
              <button
                type="button"
                onClick={() => dialogRef.current?.close()}
                aria-label="閉じる"
                className="inline-flex items-center justify-center w-10 h-10 rounded-full bg-light-surface-container-lowest border border-light-outline-variant hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <Icon name="close" size={20} />
              </button>
            )}
            <h2 id="year-book-title" className="font-headline text-headline-md">
              一年のフォトブック
            </h2>
          </div>
        </header>

        <div className="flex-1 overflow-y-auto">
          <div className="max-w-3xl mx-auto px-page-margin py-gutter-xl flex flex-col gap-gutter-xl">
            {step.name === 'loading' && (
              <p role="status" className={`${noteText} text-center`}>
                アルバムを読み込んでいます…
              </p>
            )}

            {step.name === 'unreachable' && (
              <div role="alert" className="flex flex-col items-center gap-gutter-md">
                <p className={noteText}>読み込めませんでした。通信状況を確認してください。</p>
                <button
                  type="button"
                  className={quietButton}
                  onClick={() => void load(new AbortController().signal)}
                >
                  もう一度読み込む
                </button>
              </div>
            )}

            {step.name === 'choosing' && years.length === 0 && (
              <p className={`${noteText} text-center`}>
                アルバムにはまだ写真や動画がありません。
              </p>
            )}

            {step.name === 'choosing' && years.length > 0 && (
              <>
                {/Line\//.test(navigator.userAgent) && (
                  <p className={noteText}>
                    LINEの画面では、できあがったPDFを保存できないことがあります。
                    <a
                      href="/?openExternalBrowser=1"
                      className="text-light-primary underline underline-offset-2"
                    >
                      ブラウザで開く
                    </a>
                    とスムーズです。
                  </p>
                )}
                <p className="font-body text-body-md text-pretty">
                  動画から取り出した場面と写真を、A4のPDFにまとめます。動画のそばには、スマートフォンで読み取ると再生できるコードが付きます。
                </p>

                <div className="flex flex-col gap-gutter-lg">
                  <div role="group" aria-label="年" className="flex flex-wrap gap-gutter-sm">
                    {years.map((y) => (
                      <button
                        key={y}
                        type="button"
                        aria-pressed={y === year}
                        className={chip(y === year)}
                        onClick={() => {
                          setYear(y);
                          startOver();
                        }}
                      >
                        {y}年
                      </button>
                    ))}
                  </div>
                  <div
                    role="group"
                    aria-label="だれの思い出をのせるか"
                    className="flex flex-wrap gap-gutter-sm"
                  >
                    <button
                      type="button"
                      aria-pressed={people.length === 0}
                      className={chip(people.length === 0)}
                      onClick={() => {
                        setPeople([]);
                        startOver();
                      }}
                    >
                      全員
                    </button>
                    {members.map(({ id, shortName }) => (
                      <button
                        key={id}
                        type="button"
                        aria-pressed={people.includes(id)}
                        className={chip(people.includes(id))}
                        onClick={() => {
                          setPeople((prev) =>
                            prev.includes(id) ? prev.filter((p) => p !== id) : [...prev, id],
                          );
                          startOver();
                        }}
                      >
                        {shortName}
                      </button>
                    ))}
                  </div>
                  <label className="flex flex-col gap-gutter-xs">
                    <span className="font-label text-label-md text-light-on-surface-variant">
                      表紙のタイトル
                    </span>
                    <input
                      type="text"
                      value={title}
                      maxLength={40}
                      onChange={(e) => setOwnTitle(e.target.value)}
                      className="w-full px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest border border-light-outline-variant font-body text-body-lg focus:outline-none focus:border-light-primary"
                    />
                  </label>
                </div>

                <div className="flex flex-col gap-gutter-lg">
                  <div className="flex items-start justify-between gap-gutter-md">
                    <p className={noteText}>
                      {moments.length > suggested.size
                        ? `${moments.length}件の中から、おすすめの${suggested.size}件を選んであります。`
                        : ''}
                      タップして、のせるものを変えられます。
                    </p>
                    {ownChoice && (
                      <button
                        type="button"
                        onClick={startOver}
                        className="shrink-0 font-label text-label-md text-light-primary hover:underline"
                      >
                        おすすめに戻す
                      </button>
                    )}
                  </div>
                  {moments.length === 0 && (
                    <p className={`${noteText} text-center`}>
                      この年には、選んだ人の写真や動画がありません。
                    </p>
                  )}
                  {months.map((month) => (
                    <section key={month} className="flex flex-col gap-gutter-sm">
                      <h3 className="font-title text-title-md">{month}</h3>
                      <div className="grid grid-cols-3 sm:grid-cols-5 gap-gutter-sm">
                        {moments.filter((m) => monthName(m) === month).map((m) => (
                          <MomentTile
                            key={m.id}
                            moment={m}
                            chosen={choice.has(m.id)}
                            isCover={m.id === cover?.id}
                            onToggle={() => toggle(m)}
                            onScene={() => setEditing(m)}
                            onCover={() => setOwnCover(m.id)}
                          />
                        ))}
                      </div>
                    </section>
                  ))}
                </div>
              </>
            )}

            {step.name === 'making' && (
              <div role="status" className="py-section flex flex-col items-center gap-gutter-lg">
                <p className="font-headline text-headline-sm">フォトブックをつくっています</p>
                <progress
                  value={step.done}
                  max={step.total}
                  aria-label="進み具合"
                  className="w-full max-w-sm accent-light-primary"
                />
                <p className="font-body text-body-md tabular-nums">
                  {step.done} / {step.total}件
                </p>
                <p className={`${noteText} text-center`}>
                  終わるまで、この画面を開いたままにしてください。
                  <br />
                  動画が多いと、時間がかかります。
                </p>
                <button
                  type="button"
                  className={quietButton}
                  onClick={() => making.current?.abort()}
                >
                  中止する
                </button>
              </div>
            )}

            {step.name === 'done' && <FinishedBook {...step} />}
          </div>
        </div>

        {step.name === 'choosing' && years.length > 0 && (
          <footer className="border-t border-light-outline-variant bg-light-surface-container-lowest">
            <div className="max-w-3xl mx-auto px-page-margin py-gutter-md flex flex-col gap-gutter-sm">
              {step.failed && (
                <p role="alert" className="font-body text-body-sm text-light-error">
                  フォトブックをつくれませんでした。通信状況を確認して、もう一度お試しください。
                </p>
              )}
              <div className="flex items-center justify-between gap-gutter-md">
                <div className="min-w-0">
                  <p className="font-title text-title-sm tabular-nums">
                    {chosen.length}件{chosen.length > 0 && ` · ${pages}ページ`}
                  </p>
                  <p className={noteText}>
                    {isFull
                      ? `一冊にのせられるのは${MOST_IN_A_BOOK}件までです。`
                      : '動画を読み込むので、Wi-Fiがおすすめです。'}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={chosen.length === 0}
                  onClick={() => void make()}
                  className={`${primaryButton} shrink-0`}
                >
                  PDFをつくる
                </button>
              </div>
            </div>
          </footer>
        )}
      </div>

      {editing && (
        <SceneSheet
          video={editing}
          pick={picks.get(editing.id)}
          isCover={editing.id === cover?.id}
          onPick={(second) => {
            const next = new Map(picks);
            if (second === undefined) next.delete(editing.id);
            else next.set(editing.id, second);
            setPicks(next);
          }}
          onCover={() => setOwnCover(editing.id)}
          onClose={() => setEditing(null)}
        />
      )}
    </dialog>
  );
}

function MomentTile({
  moment,
  chosen,
  isCover,
  onToggle,
  onScene,
  onCover,
}: {
  moment: MomentItem;
  chosen: boolean;
  isCover: boolean;
  onToggle: () => void;
  onScene: () => void;
  onCover: () => void;
}) {
  const kind = moment.type === 'video' ? '動画' : '写真';
  return (
    <div className="flex flex-col gap-gutter-xs">
      <button
        type="button"
        aria-pressed={chosen}
        aria-label={`${moment.shortDate}の${kind}${captionOf(moment) && `：${captionOf(moment)}`}`}
        onClick={onToggle}
        className={`relative aspect-square rounded overflow-hidden bg-light-surface-container transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:ring-light-primary ${
          chosen ? 'ring-2 ring-light-primary' : 'opacity-50'
        }`}
      >
        <SafeImage
          src={moment.imageUrl}
          alt=""
          fallbackIcon={moment.type === 'video' ? 'movie' : 'photo'}
          missingText={NO_PREVIEW}
          className="w-full h-full object-cover"
        />
        <span
          className={`absolute top-gutter-xs right-gutter-xs w-6 h-6 rounded-full flex items-center justify-center ${
            chosen
              ? 'bg-light-primary text-light-on-primary'
              : 'bg-light-surface-container-lowest/90 text-light-on-surface-variant'
          }`}
        >
          <Icon name={chosen ? 'check' : 'add'} size={16} />
        </span>
        {isCover && (
          <span className="absolute top-gutter-xs left-gutter-xs px-gutter-sm rounded-full bg-light-inverse-surface text-light-inverse-on-surface font-label text-label-sm">
            表紙
          </span>
        )}
        {moment.type === 'video' && (
          <span className="absolute bottom-gutter-xs right-gutter-xs inline-flex items-center px-gutter-xs rounded-full bg-light-inverse-surface text-light-inverse-on-surface font-mono text-mono-sm">
            <Icon name="play_arrow" size={12} filled />
            {moment.duration}
          </span>
        )}
      </button>
      {chosen && (moment.type === 'video' || !isCover) && (
        <button
          type="button"
          onClick={moment.type === 'video' ? onScene : onCover}
          className="min-h-11 font-label text-label-md text-light-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary rounded"
        >
          {moment.type === 'video' ? '場面を選ぶ' : '表紙にする'}
        </button>
      )}
    </div>
  );
}

function FinishedBook({ book, file, url }: { book: MadeBook; file: File; url: string }) {
  const canShare = navigator.canShare?.({ files: [file] }) ?? false;
  return (
    <div className="py-section flex flex-col items-center gap-gutter-lg text-center">
      <Icon name="menu_book" size={48} className="text-light-primary" />
      <div role="status" className="flex flex-col gap-gutter-xs">
        <p className="font-headline text-headline-sm">フォトブックができました</p>
        <p className={`${noteText} tabular-nums`}>
          {book.pages}ページ · {Math.max(1, Math.round(file.size / 1_000_000))}MB
        </p>
      </div>
      <div className="flex flex-wrap justify-center gap-gutter-sm">
        <a href={url} download={file.name} className={primaryButton}>
          <Icon name="download" size={18} />
          PDFを保存
        </a>
        {canShare && (
          <button
            type="button"
            className={quietButton}
            onClick={() => void navigator.share({ files: [file] }).catch(() => undefined)}
          >
            <Icon name="ios_share" size={18} />
            共有
          </button>
        )}
      </div>
      <p className={noteText}>印刷するときは、用紙をA4、倍率を100%にしてください。</p>
      {book.soft.length > 0 && (
        <p className={noteText}>
          {book.soft.length}
          件は元のファイルを開けなかったため、小さめの画像でのせました。別の端末でつくると、きれいになることがあります。
        </p>
      )}
      {book.missing.length > 0 && (
        <p className={noteText}>
          {book.missing.length}件は画像を読み込めず、日付と言葉だけをのせました。
        </p>
      )}
    </div>
  );
}
