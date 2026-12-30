import { useCallback, useEffect, useRef, useState } from 'react';
import { ApiError, api } from '../api/client';
import { Icon } from '../components/Icon';
import { useFamily } from '../family';
import { screenCopies } from '../utils/screenCopy';
import { AlbumWatch, type Link } from './albumWatch';
import { ClockStrip } from './Clock';
import { inOrder, refreshed, select, withItems, type SlideshowItem } from './items';
import { Plate } from './Plate';
import { Player, type Deck, type PlayerView } from './player';
import {
  enterFullscreen,
  isFullscreen,
  isTv,
  keepScreenOn,
  leaveFullscreen,
  moveFocus,
  remoteKey,
} from './screen';
import { keepSettings, readSettings, type FrameSettings } from './settings';
import { SettingsPanel } from './SettingsPanel';
import './slideshow.css';
import { Swipe } from './swipe';

const TICK_MS = 250;
/** How long the buttons stay after the last touch, and a short note. */
const CONTROLS_MS = 4000;
const NOTE_MS = 5000;

/** Asking who is signed in also makes the login last longer, for a frame that runs for weeks. */
async function loadItems(): Promise<SlideshowItem[]> {
  await api.getMe();
  return api.getSlideshow();
}

const playlist = (items: SlideshowItem[], settings: FrameSettings) =>
  inOrder(select(items, withItems(items, settings)), settings.order);

interface SlideshowProps {
  /** Fills the screen with this photo or video, and stays on it. */
  startWith?: string;
  onClose: () => void;
}

/**
 * The family's digital photo frame: videos and photos one after another, moved by a finger, or one
 * that stays. It hangs on a page with everything there is to choose, or fills the screen of a
 * tablet or a TV. Both are the same elements in another place, so that a video plays on.
 */
export function Slideshow({ startWith, onClose }: SlideshowProps) {
  const { name: familyName } = useFamily();
  const [items, setItems] = useState<SlideshowItem[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  // Opened from one photo, it goes on from there through the whole album.
  const [settings, setSettings] = useState<FrameSettings>(() => ({
    ...readSettings(),
    ...(startWith && { person: null, year: null }),
  }));
  const [full, setFull] = useState(startWith !== undefined);
  const [view, setView] = useState<PlayerView | null>(null);
  const [link, setLink] = useState<Link>('ok');
  const [controlsUp, setControlsUp] = useState(false);
  const [note, setNote] = useState<string | null>(null);

  const root = useRef<HTMLDivElement>(null);
  const show = useRef<HTMLElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const autoButton = useRef<HTMLButtonElement>(null);
  const fullButton = useRef<HTMLButtonElement>(null);
  const slides = useRef<[HTMLDivElement | null, HTMLDivElement | null]>([null, null]);
  const decks = useRef<[Partial<Deck>, Partial<Deck>]>([{}, {}]);
  const player = useRef<Player | null>(null);
  const order = useRef<SlideshowItem[]>([]);
  const latest = useRef({ view, settings, full });
  latest.current = { view, settings, full };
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

  const showControls = useCallback((ms = CONTROLS_MS) => {
    setControlsUp(true);
    clearTimeout(controlsTimer.current);
    controlsTimer.current = setTimeout(() => {
      setControlsUp(false);
      // A button that is gone would keep the keys of a remote.
      if (latest.current.full) root.current?.focus();
    }, ms);
  }, []);

  const say = useCallback((text: string) => {
    setNote(text);
    clearTimeout(noteTimer.current);
    noteTimer.current = setTimeout(() => setNote(null), NOTE_MS);
  }, []);

  /** The full screen has its own step in the history, unless it opened that way. */
  const ownStep = useRef(false);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  // The back button closes the frame instead of leaving the album.
  const close = useCallback(() => window.history.back(), []);
  useEffect(() => {
    window.history.pushState({ slideshow: true }, '');
    const handlePop = () => {
      if (!ownStep.current) {
        onCloseRef.current();
        return;
      }
      ownStep.current = false;
      setFull(false);
      leaveFullscreen();
    };
    window.addEventListener('popstate', handlePop);
    return () => window.removeEventListener('popstate', handlePop);
  }, []);

  const showHint = useCallback((kept: boolean) => {
    const [move, touch] = isTv(navigator.userAgent)
      ? ['左右のボタン', '決定ボタン']
      : ['スワイプ', 'タップ'];
    say(
      kept
        ? `${move}で前後へ。${touch}で自動再生になります。`
        : `${move}で前後へ。${touch}でその1枚を飾ったままにできます。`,
    );
  }, [say]);

  const fillScreen = useCallback(() => {
    if (root.current) enterFullscreen(root.current);
    window.history.pushState({ slideshow: 'full' }, '');
    ownStep.current = true;
    setFull(true);
    // Browsers give the sound back in answer to a tap, and this is one.
    if (latest.current.view?.soundRefused) player.current?.setSound(true);
    root.current?.focus();
    showControls();
    showHint(latest.current.view?.kept ?? false);
  }, [showControls, showHint]);

  const backToPage = useCallback(() => {
    if (ownStep.current) {
      window.history.back();
    } else {
      setFull(false);
      leaveFullscreen();
    }
  }, []);

  useEffect(() => {
    let was = isFullscreen();
    // The browser has its own ways out, like the Esc key or a swipe down on an iPad.
    const handleFullscreen = () => {
      if (was && !isFullscreen() && latest.current.full) backToPage();
      was = isFullscreen();
    };
    document.addEventListener('fullscreenchange', handleFullscreen);
    document.addEventListener('webkitfullscreenchange', handleFullscreen);
    return () => {
      document.removeEventListener('fullscreenchange', handleFullscreen);
      document.removeEventListener('webkitfullscreenchange', handleFullscreen);
    };
  }, [backToPage]);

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

  const begin = useCallback(
    (list: SlideshowItem[]) => {
      if (list.length === 0) return;
      const { photoSeconds, sound } = latest.current.settings;
      order.current = list;
      // Copies, because React empties its own when the frame closes, before the player lets go.
      const [first, second] = decks.current as [Deck, Deck];
      player.current = new Player([{ ...first }, { ...second }], list, {
        photoSeconds,
        sound,
        loadVideosAhead: !isTv(navigator.userAgent),
        onChange: setView,
        // A TV has too little memory for this. Whatever else runs the frame goes through the whole
        // album, also the photos that nobody opens.
        onPhoto: isTv(navigator.userAgent)
          ? undefined
          : (item, picture) => {
              if (item.lacksCopy) void screenCopies.fromScreen(item.id, item.mediaUrl, picture);
            },
      });
      player.current.start({ id: startWith, kept: startWith !== undefined });
    },
    [startWith],
  );

  // The frame plays as soon as it hangs there.
  useEffect(() => {
    if (!items || player.current) return;
    begin(playlist(items, latest.current.settings));
    if (startWith) showHint(true);
  }, [items, begin, startWith, showHint]);

  const change = (patch: Partial<FrameSettings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    keepSettings(patch);
    if (patch.photoSeconds) player.current?.setPhotoSeconds(patch.photoSeconds);
    if (items && ('person' in patch || 'year' in patch || 'order' in patch)) {
      order.current = playlist(items, next);
      player.current?.switchTo(order.current);
    }
  };

  const playing = view !== null;
  // The keys go to the frame, not to what is under it: on a TV, to the button it is there for.
  useEffect(() => {
    const target = playing && !latest.current.full ? fullButton : root;
    target.current?.focus({ preventScroll: true });
  }, [playing]);
  const watch = useRef<AlbumWatch | null>(null);
  useEffect(() => {
    if (!playing) return;
    const album = new AlbumWatch({
      load: loadItems,
      isLoggedOut: (err) => err instanceof ApiError && (err.status === 401 || err.status === 403),
      onLink: setLink,
      onItems: (list, back) => {
        setItems(list);
        const now = latest.current.view;
        if (!now || !player.current) return;
        const next = playlist(list, latest.current.settings);
        if (next.length === 0) {
          // The last one was deleted.
          player.current.destroy();
          player.current = null;
          setView(null);
          return;
        }
        const running = refreshed(order.current, next, now.item.id);
        order.current = running.length > 0 ? running : next;
        player.current.update(order.current);
        if (back || now.failed || now.kept) player.current.recover();
      },
    });
    watch.current = album;
    const timer = setInterval(() => {
      if (document.visibilityState !== 'visible') return;
      player.current?.tick(TICK_MS / 1000);
      album.tick(TICK_MS / 1000, latest.current.view?.failed);
      // Four times a second is too often for React on an old tablet.
      if (bar.current) bar.current.style.transform = `scaleX(${player.current?.progress() ?? 0})`;
    }, TICK_MS);
    const lookNow = () => {
      if (document.visibilityState === 'visible') void album.look();
    };
    const letScreenSleep = keepScreenOn();
    window.addEventListener('online', lookNow);
    document.addEventListener('visibilitychange', lookNow);
    return () => {
      album.stop();
      watch.current = null;
      clearInterval(timer);
      letScreenSleep();
      window.removeEventListener('online', lookNow);
      document.removeEventListener('visibilitychange', lookNow);
    };
  }, [playing]);

  const shownId = view?.item.id;
  const failed = view?.failed ?? false;
  const trouble = failed || (view?.unplayable ?? false);
  useEffect(() => {
    if (trouble) watch.current?.suspect();
  }, [trouble, shownId]);

  // Whoever is there has to know that a touch brings the sound.
  const soundRefused = view?.soundRefused ?? false;
  useEffect(() => {
    if (soundRefused) showControls(NOTE_MS);
  }, [soundRefused, showControls]);

  const toggleAuto = useCallback(() => {
    const now = latest.current.view;
    if (!now) return;
    player.current?.toggleKept();
    if (now.kept) say('また自動で切り替わります');
    else if (now.item.type === 'video') say('この動画をくり返し流します');
    else say('この1枚を飾ったままにします');
  }, [say]);

  const setSound = (sound: boolean) => {
    player.current?.setSound(sound);
    setSettings({ ...settings, sound });
    keepSettings({ sound });
  };

  /** A tap on the picture, or OK on a remote. */
  const press = useCallback(() => {
    const now = latest.current.view;
    if (!now) return;
    if (now.failed) player.current?.recover();
    else if (now.soundRefused) player.current?.setSound(true);
    else toggleAuto();
    showControls();
  }, [toggleAuto, showControls]);

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      const key = remoteKey(event);
      if (!key || !root.current || !show.current) return;
      const onButton = document.activeElement?.matches('button, a') ?? false;
      if (key === 'ok' && onButton) return;
      event.preventDefault();
      if (key === 'back') {
        if (full && ownStep.current) backToPage();
        else close();
      } else if (key === 'ok') {
        press();
      } else if (!full) {
        moveFocus(root.current, key);
      } else if (onButton) {
        moveFocus(show.current, key);
        showControls();
      } else if (key === 'left' || key === 'right') {
        player.current?.go(key === 'left' ? -1 : 1);
      } else {
        showControls();
        autoButton.current?.focus();
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [full, close, backToPage, press, showControls]);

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

  /** In full screen the focus goes back, so that OK on the remote means the picture again. */
  const control = (action: () => void) => () => {
    action();
    if (!latest.current.full) return;
    showControls();
    root.current?.focus();
  };

  const running = view !== null && !failed && link !== 'loggedOut';
  const hint =
    link === 'offline'
      ? '通信が切れています。つながると自動で戻ります。'
      : view?.unplayable
        ? 'この動画は、この画面では再生できません'
        : view?.soundRefused && view.item.type === 'video'
          ? 'タップすると音が出ます'
          : null;

  return (
    <div
      ref={root}
      role="dialog"
      aria-modal="true"
      aria-label="おうちのフォトフレーム"
      tabIndex={-1}
      className={`ss ${full ? 'ss-full' : 'ss-page'} ${controlsUp ? 'ss-touched' : ''}`}
    >
      <header className="ss-on-page sticky top-0 z-30 bg-light-surface border-b border-light-outline-variant">
        <div
          data-row
          className="ss-width flex items-center justify-between gap-gutter-sm px-page-margin py-gutter-md"
        >
          <button
            type="button"
            aria-label="フォトフレームを閉じる"
            onClick={close}
            className="tap inline-flex items-center justify-center w-10 h-10 shrink-0 rounded-full bg-light-surface-container-lowest border border-light-outline-variant text-light-on-surface"
          >
            <Icon name="arrow_back" />
          </button>
          <h2 className="flex-1 min-w-0 font-headline text-headline-sm text-light-on-surface truncate">
            おうちのフォトフレーム
          </h2>
          <span className="inline-flex items-center gap-gutter-xs max-w-[40%] shrink-0 px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-primary">
            <Icon name="favorite" size={15} filled />
            <span className="font-label text-label-sm truncate">{familyName}</span>
          </span>
        </div>
      </header>

      <div className="ss-width ss-columns px-page-margin py-gutter-lg">
        <section ref={show} aria-label="フォトフレーム" className="ss-show">
          {settings.clock && !full && <ClockStrip />}

          <div className="ss-bezel" data-style={settings.style}>
            <div className="ss-mat">
              <div className="ss-well" data-row>
                {/* Always here: the video elements that a tap once let play with sound must stay. */}
                <div
                  ref={stage}
                  className="ss-stage"
                  onClick={() => {
                    if (playing && !swipe.current?.tookClick()) press();
                  }}
                  onPointerDown={(e) => swipe.current?.down(e.nativeEvent)}
                  onPointerMove={(e) => {
                    swipe.current?.move(e.nativeEvent);
                    if (full && e.pointerType === 'mouse' && e.buttons === 0) showControls();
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
                {running && hint && <p className="ss-hint">{hint}</p>}

                {running && (
                  <>
                    <div className="ss-progress">
                      <div ref={bar} />
                    </div>
                    {view.item.type === 'video' && !view.unplayable && (
                      <button
                        type="button"
                        aria-label={view.paused ? '動画を再生' : '動画を一時停止'}
                        onClick={control(() => player.current?.togglePaused())}
                        className="ss-pill ss-top-left ss-fades"
                      >
                        <Icon name={view.paused ? 'play_arrow' : 'pause'} size={16} filled />
                        <span>{['動画', view.item.length].filter(Boolean).join(' · ')}</span>
                      </button>
                    )}
                    <span className="ss-pill ss-top-right ss-fades">
                      {view.position} / {view.total}
                    </span>
                    <div className="ss-corner ss-fades">
                      {view.item.type === 'video' && (
                        <button
                          type="button"
                          aria-label={view.sound ? '音を消す' : '音を出す'}
                          onClick={control(() => setSound(!view.sound))}
                          className="ss-pill"
                        >
                          <Icon name={view.sound ? 'volume_up' : 'volume_off'} size={22} />
                        </button>
                      )}
                      <button
                        ref={fullButton}
                        type="button"
                        onClick={full ? backToPage : fillScreen}
                        aria-label={full ? '全画面をやめる' : '全画面で飾る'}
                        className="ss-pill"
                      >
                        <Icon name={full ? 'fullscreen_exit' : 'fullscreen'} size={24} />
                      </button>
                    </div>
                  </>
                )}

                {view && link === 'loggedOut' ? (
                  <Message text="ログインの有効期限が切れました。もう一度ログインしてから、開き直してください。">
                    <a className={BUTTON} href={api.lineLoginUrl()}>
                      LINEでログイン
                    </a>
                  </Message>
                ) : failed ? (
                  <Message
                    text={
                      link === 'offline'
                        ? '通信が切れています。つながると自動で戻ります。'
                        : '写真や動画を読み込めませんでした。しばらくすると、もう一度試します。'
                    }
                  >
                    <button
                      type="button"
                      className={BUTTON}
                      onClick={control(() => player.current?.recover())}
                    >
                      もう一度
                    </button>
                  </Message>
                ) : view ? null : loadError ? (
                  <Message text={loadError}>
                    <button type="button" className={BUTTON} onClick={load}>
                      もう一度
                    </button>
                  </Message>
                ) : items ? (
                  <Message text="まだ思い出がありません" />
                ) : (
                  <p className="ss-waiting" role="status">
                    読み込み中...
                  </p>
                )}
              </div>
              {view && <Plate item={view.item} withClock={full && settings.clock} />}
            </div>
          </div>

          {view && (
            <div className="ss-controls ss-fades" data-row>
              <RoundButton
                label="前の思い出"
                icon="chevron_left"
                onClick={control(() => player.current?.go(-1))}
              />
              <button
                ref={autoButton}
                type="button"
                aria-pressed={!view.kept}
                onClick={control(toggleAuto)}
                className="inline-flex items-center justify-center gap-gutter-sm h-12 min-w-[176px] shrink-0 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-label-lg shadow-sm"
              >
                <Icon name={view.kept ? 'play_arrow' : 'pause'} size={22} filled />
                {view.kept ? '自動再生する' : '自動再生中'}
              </button>
              <RoundButton
                label="次の思い出"
                icon="chevron_right"
                onClick={control(() => player.current?.go(1))}
              />
            </div>
          )}
        </section>

        {items && items.length > 0 && (
          <div className="ss-on-page min-w-0">
            <SettingsPanel
              items={items}
              selection={withItems(items, settings)}
              count={view?.total ?? 0}
              settings={settings}
              onChange={change}
            />
          </div>
        )}
      </div>

      {full && running && note && (
        <p key={note} className="ss-note" role="status">
          {note}
        </p>
      )}
    </div>
  );
}

const BUTTON =
  'inline-flex items-center justify-center h-11 px-gutter-xl rounded-full bg-light-primary text-light-on-primary font-label text-label-lg';

function Message({ text, children }: { text: string; children?: React.ReactNode }) {
  return (
    <div className="ss-message" role="alert">
      <p>{text}</p>
      {children}
    </div>
  );
}

function RoundButton({
  label,
  icon,
  onClick,
}: {
  label: string;
  icon: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className="inline-flex items-center justify-center w-11 h-11 shrink-0 rounded-full bg-light-surface-container-lowest border border-light-outline-variant text-light-on-surface"
    >
      <Icon name={icon} size={24} />
    </button>
  );
}
