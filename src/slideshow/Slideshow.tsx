import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ApiError, api } from '../api/client';
import { Icon } from '../components/Icon';
import { SafeImage } from '../components/SafeImage';
import { useFamily } from '../family';
import { AlbumWatch, type Link } from './albumWatch';
import {
  countLabel,
  dayLabel,
  refreshed,
  select,
  shuffled,
  yearsIn,
  type Selection,
  type SlideshowItem,
} from './items';
import { Player, type Deck, type PlayerView } from './player';
import {
  canBeFullscreen,
  enterFullscreen,
  isFullscreen,
  isTv,
  keepScreenOn,
  leaveFullscreen,
  moveFocus,
  remoteKey,
} from './screen';
import './slideshow.css';
import { Swipe } from './swipe';

const TICK_MS = 250;
/** How long the words stay over a video, the buttons after the last touch, and a short note. */
const WORDS_MS = 8000;
const CONTROLS_MS = 4000;
const NOTE_MS = 5000;

const EVERYTHING: Selection = { person: null, year: null };

/** Asking who is signed in also makes the login last longer, for a frame that runs for weeks. */
async function loadItems(): Promise<SlideshowItem[]> {
  await api.getMe();
  return api.getSlideshow();
}

interface SlideshowProps {
  /** Begins with this photo or video, and stays on it. */
  startWith?: string;
  onClose: () => void;
}

/**
 * The family's videos and photos on a tablet or a TV, as in a digital frame: one after another,
 * moved by a finger, or one that stays.
 */
export function Slideshow({ startWith, onClose }: SlideshowProps) {
  const [items, setItems] = useState<SlideshowItem[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selection, setSelection] = useState(EVERYTHING);
  const [shuffle, setShuffle] = useState(false);
  const [clip, setClip] = useState(true);
  const [framed, setFramed] = useState(true);
  const [view, setView] = useState<PlayerView | null>(null);
  const [link, setLink] = useState<Link>('ok');
  const [wordsUp, setWordsUp] = useState(true);
  const [controlsUp, setControlsUp] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [fullscreen, setFullscreen] = useState(isFullscreen);

  const root = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const startButton = useRef<HTMLButtonElement>(null);
  const slides = useRef<[HTMLDivElement | null, HTMLDivElement | null]>([null, null]);
  const decks = useRef<[Partial<Deck>, Partial<Deck>]>([{}, {}]);
  const player = useRef<Player | null>(null);
  const order = useRef<SlideshowItem[]>([]);
  const latestView = useRef<PlayerView | null>(null);
  latestView.current = view;
  const latestDeck = useRef<0 | 1>(0);
  if (view) latestDeck.current = view.deck;
  const controlsTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const noteTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const load = useCallback(() => {
    setLoadError(null);
    loadItems()
      .then(setItems)
      .catch((err: Error) => setLoadError(err.message));
  }, []);
  useEffect(load, [load]);

  // The back button closes the slideshow instead of leaving the album.
  const close = useCallback(() => window.history.back(), []);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  useEffect(() => {
    window.history.pushState({ slideshow: true }, '');
    const handlePop = () => onCloseRef.current();
    window.addEventListener('popstate', handlePop);
    return () => window.removeEventListener('popstate', handlePop);
  }, []);

  const chosen = useMemo(() => select(items ?? [], selection), [items, selection]);

  const stop = useCallback(() => {
    player.current?.destroy();
    player.current = null;
    setView(null);
    setNote(null);
    setLink('ok');
    leaveFullscreen();
    // It was opened from one photo, so that is where it goes back to.
    if (startWith) close();
  }, [startWith, close]);
  useEffect(
    () => () => {
      player.current?.destroy();
      player.current = null;
      clearTimeout(controlsTimer.current);
      clearTimeout(noteTimer.current);
      leaveFullscreen();
    },
    [],
  );

  const showControls = useCallback((ms = CONTROLS_MS) => {
    setControlsUp(true);
    clearTimeout(controlsTimer.current);
    controlsTimer.current = setTimeout(() => setControlsUp(false), ms);
  }, []);

  const say = useCallback((text: string) => {
    setNote(text);
    clearTimeout(noteTimer.current);
    noteTimer.current = setTimeout(() => setNote(null), NOTE_MS);
  }, []);

  const begin = (list: SlideshowItem[], from?: { id: string; kept: boolean }) => {
    order.current = list;
    player.current = new Player(decks.current as [Deck, Deck], list, {
      clipLongVideos: clip,
      loadVideosAhead: !isTv(navigator.userAgent),
      onChange: setView,
    });
    player.current.start(from);
    root.current?.focus();
    const [move, touch] = isTv(navigator.userAgent)
      ? ['左右のボタン', '決定ボタン']
      : ['スワイプ', 'タップ'];
    say(
      from?.kept
        ? `${move}で前後へ。${touch}で自動の切り替えになります。`
        : `${move}で前後へ。${touch}でその1枚を飾ったままにできます。`,
    );
  };

  const start = () => {
    if (chosen.length === 0 || player.current) return;
    // All of this has to happen inside the tap: see Player.start.
    begin(shuffle ? shuffled(chosen) : chosen);
    if (root.current) enterFullscreen(root.current);
  };

  const beginLatest = useRef(begin);
  beginLatest.current = begin;
  useEffect(() => {
    if (!startWith || !items || player.current) return;
    if (items.some((item) => item.id === startWith)) {
      beginLatest.current(items, { id: startWith, kept: true });
    }
  }, [startWith, items]);

  const playing = view !== null;
  const selected = useRef(selection);
  selected.current = selection;
  const watch = useRef<AlbumWatch | null>(null);
  useEffect(() => {
    if (!playing) {
      startButton.current?.focus();
      return;
    }
    const album = new AlbumWatch({
      load: loadItems,
      isLoggedOut: (err) => err instanceof ApiError && (err.status === 401 || err.status === 403),
      onLink: setLink,
      onItems: (latest, back) => {
        setItems(latest);
        const now = latestView.current;
        const next = select(latest, selected.current);
        if (!now || !player.current) return;
        if (next.length === 0) {
          stop();
          return;
        }
        order.current = refreshed(order.current, next, now.item.id);
        player.current.update(order.current);
        if (back || now.failed || now.kept) player.current.recover();
      },
    });
    watch.current = album;
    const timer = setInterval(() => {
      if (document.visibilityState !== 'visible') return;
      player.current?.tick(TICK_MS / 1000);
      album.tick(TICK_MS / 1000, latestView.current?.failed);
    }, TICK_MS);
    const lookNow = () => {
      if (document.visibilityState === 'visible') void album.look();
    };
    const letScreenSleep = keepScreenOn();
    const handleFullscreen = () => {
      setFullscreen(isFullscreen());
      showControls();
    };
    handleFullscreen();
    window.addEventListener('online', lookNow);
    document.addEventListener('visibilitychange', lookNow);
    document.addEventListener('fullscreenchange', handleFullscreen);
    document.addEventListener('webkitfullscreenchange', handleFullscreen);
    return () => {
      album.stop();
      watch.current = null;
      clearInterval(timer);
      letScreenSleep();
      window.removeEventListener('online', lookNow);
      document.removeEventListener('visibilitychange', lookNow);
      document.removeEventListener('fullscreenchange', handleFullscreen);
      document.removeEventListener('webkitfullscreenchange', handleFullscreen);
    };
  }, [playing, stop, showControls]);

  // The start button appears once the list has come.
  const ready = items !== null;
  useEffect(() => {
    if (ready) startButton.current?.focus();
  }, [ready]);

  const shownId = view?.item.id;
  useEffect(() => {
    setWordsUp(true);
    const timer = setTimeout(() => setWordsUp(false), WORDS_MS);
    return () => clearTimeout(timer);
  }, [shownId]);

  const failed = view?.failed ?? false;
  const trouble = failed || (view?.unplayable ?? false);
  useEffect(() => {
    if (trouble) watch.current?.suspect();
  }, [trouble, shownId]);

  // Whoever is there has to know that a touch brings the sound.
  const soundRefused = view?.soundRefused ?? false;
  useEffect(() => {
    if (soundRefused) showControls(WORDS_MS);
  }, [soundRefused, showControls]);

  const toggleKept = useCallback(() => {
    const now = latestView.current;
    if (!now) return;
    player.current?.toggleKept();
    if (now.kept) say('また自動で切り替わります');
    else if (now.item.type === 'video') say('この動画をくり返し流します');
    else say('この1枚を飾ったままにします');
  }, [say]);

  /** A tap, or OK on a remote. */
  const press = useCallback(() => {
    const now = latestView.current;
    if (!now) return;
    if (now.failed) player.current?.recover();
    else if (now.soundRefused) player.current?.setSound(true);
    else toggleKept();
    showControls();
  }, [toggleKept, showControls]);

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      const key = remoteKey(event);
      if (!key || !root.current) return;
      const onButton = document.activeElement instanceof HTMLButtonElement;
      if (!playing) {
        if (key === 'ok') {
          if (onButton) return;
          startButton.current?.focus();
        } else if (key === 'back') {
          close();
        } else {
          moveFocus(root.current, key);
        }
        event.preventDefault();
        return;
      }
      if (key === 'ok' && (onButton || document.activeElement?.matches('a'))) return;
      event.preventDefault();
      if (key === 'back') stop();
      else if (key === 'left') player.current?.go(-1);
      else if (key === 'right') player.current?.go(1);
      else if (key === 'ok') press();
      else showControls();
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [playing, close, stop, press, showControls]);

  const swipe = useRef<Swipe | null>(null);
  useEffect(() => {
    if (!playing || !stage.current) return;
    const slide = (d: 0 | 1) => slides.current[d] as HTMLDivElement;
    swipe.current = new Swipe(stage.current, {
      current: () => slide(latestDeck.current),
      bringUp: (step) => {
        const d = player.current?.bringUp(step) ?? null;
        return d === null ? null : slide(d);
      },
      go: (step) => player.current?.go(step),
      letGo: () => player.current?.letGo(),
    });
    return () => {
      swipe.current?.cancel();
      swipe.current?.settle();
      swipe.current = null;
    };
  }, [playing]);
  /** Gives the focus back, so that OK on the remote means the picture again. */
  const control = (action: () => void) => () => {
    action();
    showControls();
    root.current?.focus();
  };

  const opensOne =
    startWith !== undefined &&
    loadError === null &&
    (items === null || items.some((item) => item.id === startWith));
  const running = view !== null && !view.failed && link !== 'loggedOut';
  const wordsShown =
    view !== null && (framed || view.shows !== 'video' || wordsUp || controlsUp);

  return (
    <div
      ref={root}
      role="dialog"
      aria-modal="true"
      aria-label="フォトフレーム"
      tabIndex={-1}
      className={`ss ${framed ? 'ss-framed' : ''} ${playing && !controlsUp ? 'ss-still-hands' : ''}`}
    >
      {/* Always here, so that the tap on the start button finds the video elements. */}
      <div
        ref={stage}
        className="ss-stage"
        onClick={() => {
          if (playing && !swipe.current?.tookClick()) press();
        }}
        onPointerDown={(e) => swipe.current?.down(e.nativeEvent)}
        onPointerMove={(e) => {
          swipe.current?.move(e.nativeEvent);
          if (playing && e.pointerType === 'mouse' && e.buttons === 0) showControls();
        }}
        onPointerUp={(e) => swipe.current?.up(e.nativeEvent)}
        onPointerCancel={() => swipe.current?.cancel()}
      >
        {([0, 1] as const).map((d) => {
          const shows = view?.deck === d ? view.shows : null;
          return (
            <div
              key={d}
              className={`ss-deck ${shows ? 'ss-on' : ''}`}
              data-shows={shows}
              ref={(el) => void (slides.current[d] = el)}
            >
              <canvas
                className="ss-backdrop"
                ref={(el) => void (decks.current[d].backdrop = el ?? undefined)}
              />
              <div
                className="ss-mount"
                ref={(el) => void (decks.current[d].mount = el ?? undefined)}
              >
                <img
                  className="ss-still"
                  alt=""
                  draggable={false}
                  ref={(el) => void (decks.current[d].still = el ?? undefined)}
                />
                <img
                  className="ss-photo"
                  alt=""
                  draggable={false}
                  ref={(el) => void (decks.current[d].photo = el ?? undefined)}
                />
                {/* Sent to a TV with AirPlay, the video stays in the page with its words. */}
                <video
                  className="ss-video"
                  playsInline
                  disableRemotePlayback
                  ref={(el) => void (decks.current[d].video = el ?? undefined)}
                />
              </div>
            </div>
          );
        })}
      </div>

      {running && view.waiting && (
        <p key={view.item.id} className="ss-waiting" role="status">
          {view.item.type === 'video' ? '動画' : '写真'}を読み込み中です
        </p>
      )}

      {running && (
        <div className={`ss-words ${wordsShown ? '' : 'ss-away'}`} aria-live="off">
          {view.item.dayKnown && <p className="ss-day">{dayLabel(view.item.day)}</p>}
          {view.item.caption && <p className="ss-caption">{view.item.caption}</p>}
          {link === 'offline' ? (
            <p className="ss-hint">通信が切れています。つながると自動で戻ります。</p>
          ) : (
            view.unplayable && (
              <p className="ss-hint">この動画は、この画面では再生できません</p>
            )
          )}
        </div>
      )}

      {running && note && (
        <p key={note} className="ss-note" role="status">
          {note}
        </p>
      )}

      {running && (
        <div className={`ss-controls ${controlsUp ? '' : 'ss-away'}`}>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.go(-1))}
          >
            <Icon name="skip_previous" filled />
            <span>前へ</span>
          </button>
          <button type="button" className="ss-button" onClick={control(toggleKept)}>
            <Icon name={view.kept ? 'slideshow' : 'filter_frames'} />
            <span>
              {view.kept
                ? '自動で切り替える'
                : view.item.type === 'video'
                  ? 'この動画をくり返す'
                  : 'この1枚を飾る'}
            </span>
          </button>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.go(1))}
          >
            <Icon name="skip_next" filled />
            <span>次へ</span>
          </button>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.setSound(!view.sound))}
          >
            <Icon name={view.sound ? 'volume_up' : 'volume_off'} />
            <span>{view.sound ? '音を消す' : '音を出す'}</span>
          </button>
          {!fullscreen && root.current && canBeFullscreen(root.current) && (
            <button
              type="button"
              className="ss-button"
              onClick={control(() => root.current && enterFullscreen(root.current))}
            >
              <Icon name="fullscreen" />
              <span>全画面</span>
            </button>
          )}
          <button type="button" className="ss-button" onClick={stop}>
            <Icon name="close" />
            <span>終わる</span>
          </button>
          <span className="ss-position">
            {view.position} / {view.total}
          </span>
        </div>
      )}

      {view && link === 'loggedOut' && (
        <div className="ss-message" role="alert">
          <p>ログインの有効期限が切れました。もう一度ログインしてから、開き直してください。</p>
          <div className="ss-row">
            <a className="ss-button" href={api.lineLoginUrl()}>
              LINEでログイン
            </a>
            <button type="button" className="ss-button" onClick={stop}>
              終わる
            </button>
          </div>
        </div>
      )}

      {failed && link !== 'loggedOut' && (
        <div className="ss-message" role="alert">
          <p>
            {link === 'offline'
              ? '通信が切れています。つながると自動で戻ります。'
              : '写真や動画を読み込めませんでした。しばらくすると、もう一度試します。'}
          </p>
          <div className="ss-row">
            <button
              type="button"
              className="ss-button"
              onClick={control(() => player.current?.recover())}
            >
              もう一度
            </button>
            <button type="button" className="ss-button" onClick={stop}>
              終わる
            </button>
          </div>
        </div>
      )}

      {!playing && opensOne && <p className="ss-message">読み込み中...</p>}

      {!playing && !opensOne && (
        <Chooser
          items={items}
          chosen={chosen}
          loadError={loadError}
          selection={selection}
          onSelect={setSelection}
          shuffle={shuffle}
          onShuffle={setShuffle}
          clip={clip}
          onClip={setClip}
          framed={framed}
          onFramed={setFramed}
          startButton={startButton}
          onStart={start}
          onRetry={load}
          onClose={close}
        />
      )}
    </div>
  );
}

interface ChooserProps {
  items: SlideshowItem[] | null;
  chosen: SlideshowItem[];
  loadError: string | null;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  shuffle: boolean;
  onShuffle: (on: boolean) => void;
  clip: boolean;
  onClip: (on: boolean) => void;
  framed: boolean;
  onFramed: (on: boolean) => void;
  startButton: React.RefObject<HTMLButtonElement | null>;
  onStart: () => void;
  onRetry: () => void;
  onClose: () => void;
}

function Chooser({
  items,
  chosen,
  loadError,
  selection,
  onSelect,
  shuffle,
  onShuffle,
  clip,
  onClip,
  framed,
  onFramed,
  startButton,
  onStart,
  onRetry,
  onClose,
}: ChooserProps) {
  const { members } = useFamily();
  const people = members.filter((m) => items?.some((item) => item.people.includes(m.id)));
  const years = yearsIn(select(items ?? [], { person: selection.person, year: null }));

  const choosePerson = (person: string | null) => {
    const hasYear = select(items ?? [], { person, year: selection.year }).length > 0;
    onSelect({ person, year: hasYear ? selection.year : null });
  };

  return (
    <div className="ss-chooser">
      <header className="ss-top" data-row>
        <h2>フォトフレーム</h2>
        <button type="button" className="ss-button" onClick={onClose}>
          <Icon name="close" />
          <span>閉じる</span>
        </button>
      </header>

      {loadError ? (
        <div className="ss-message" role="alert" data-row>
          <p>{loadError}</p>
          <button type="button" className="ss-button" onClick={onRetry}>
            もう一度
          </button>
        </div>
      ) : !items ? (
        <p className="ss-message">読み込み中...</p>
      ) : items.length === 0 ? (
        <p className="ss-message">まだ思い出がありません</p>
      ) : (
        <>
          <section>
            <h3 id="ss-who">だれの思い出</h3>
            <div className="ss-row" role="group" aria-labelledby="ss-who" data-row>
              <Choice on={selection.person === null} onClick={() => choosePerson(null)}>
                全員
              </Choice>
              {people.map((member) => (
                <Choice
                  key={member.id}
                  on={selection.person === member.id}
                  onClick={() => choosePerson(member.id)}
                >
                  <SafeImage
                    src={member.avatar}
                    alt=""
                    fallbackLabel={member.shortName.slice(0, 1)}
                    className="ss-avatar"
                  />
                  {member.shortName}
                </Choice>
              ))}
            </div>
          </section>

          <section>
            <h3 id="ss-when">いつの思い出</h3>
            <div className="ss-row" role="group" aria-labelledby="ss-when" data-row>
              <Choice
                on={selection.year === null}
                onClick={() => onSelect({ ...selection, year: null })}
              >
                すべて
              </Choice>
              {years.map((year) => (
                <Choice
                  key={year}
                  on={selection.year === year}
                  onClick={() => onSelect({ ...selection, year })}
                >
                  {year}年
                </Choice>
              ))}
            </div>
          </section>

          <section>
            <h3 id="ss-how">飾り方</h3>
            <div className="ss-row" role="group" aria-labelledby="ss-how" data-row>
              <Choice on={framed} onClick={() => onFramed(!framed)}>
                額縁に入れる
              </Choice>
              <Choice on={shuffle} onClick={() => onShuffle(!shuffle)}>
                順番を混ぜる
              </Choice>
              <Choice on={clip} onClick={() => onClip(!clip)}>
                長い動画は1分まで
              </Choice>
            </div>
          </section>

          <div className="ss-start" data-row>
            <button type="button" ref={startButton} className="ss-button" onClick={onStart}>
              <Icon name="play_arrow" filled />
              <span>はじめる</span>
            </button>
            <p>{countLabel(chosen)}</p>
          </div>
        </>
      )}
    </div>
  );
}

function Choice({
  on,
  onClick,
  children,
}: {
  on: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button type="button" aria-pressed={on} className="ss-choice" onClick={onClick}>
      {children}
    </button>
  );
}
