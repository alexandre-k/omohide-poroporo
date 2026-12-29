import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../api/client';
import { Icon } from '../components/Icon';
import { SafeImage } from '../components/SafeImage';
import { useFamily } from '../family';
import {
  countLabel,
  dayLabel,
  select,
  shuffled,
  yearsIn,
  type Selection,
  type SlideshowItem,
} from './items';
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
import './slideshow.css';

const TICK_MS = 250;
/** How long the words stay over a video, and the buttons after the last touch. */
const WORDS_MS = 8000;
const CONTROLS_MS = 4000;

interface SlideshowProps {
  onClose: () => void;
}

/** The family's videos and photos, one after another, for a TV or a tablet across the room. */
export function Slideshow({ onClose }: SlideshowProps) {
  const [items, setItems] = useState<SlideshowItem[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selection, setSelection] = useState<Selection>({ person: null, year: null });
  const [shuffle, setShuffle] = useState(false);
  const [clip, setClip] = useState(true);
  const [view, setView] = useState<PlayerView | null>(null);
  const [wordsUp, setWordsUp] = useState(true);
  const [controlsUp, setControlsUp] = useState(false);

  const root = useRef<HTMLDivElement>(null);
  const startButton = useRef<HTMLButtonElement>(null);
  const decks = useRef<[Partial<Deck>, Partial<Deck>]>([{}, {}]);
  const player = useRef<Player | null>(null);
  const controlsTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const load = useCallback(() => {
    setLoadError(null);
    api
      .getSlideshow()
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
    leaveFullscreen();
  }, []);
  useEffect(
    () => () => {
      player.current?.destroy();
      clearTimeout(controlsTimer.current);
      leaveFullscreen();
    },
    [],
  );

  const start = () => {
    if (chosen.length === 0 || player.current) return;
    // All of this has to happen inside the tap: see Player.start.
    player.current = new Player(
      decks.current as [Deck, Deck],
      shuffle ? shuffled(chosen) : chosen,
      { clipLongVideos: clip, loadVideosAhead: !isTv(navigator.userAgent), onChange: setView },
    );
    player.current.start();
    if (root.current) enterFullscreen(root.current);
    root.current?.focus();
  };

  const playing = view !== null;
  useEffect(() => {
    if (!playing) {
      startButton.current?.focus();
      return;
    }
    const timer = setInterval(() => {
      if (document.visibilityState === 'visible') player.current?.tick(TICK_MS / 1000);
    }, TICK_MS);
    const letScreenSleep = keepScreenOn();
    const handleFullscreen = () => {
      if (!isFullscreen()) stop();
    };
    document.addEventListener('fullscreenchange', handleFullscreen);
    document.addEventListener('webkitfullscreenchange', handleFullscreen);
    return () => {
      clearInterval(timer);
      letScreenSleep();
      document.removeEventListener('fullscreenchange', handleFullscreen);
      document.removeEventListener('webkitfullscreenchange', handleFullscreen);
    };
  }, [playing, stop]);

  // The start button appears once the list has come.
  const ready = items !== null;
  useEffect(() => {
    if (ready) startButton.current?.focus();
  }, [ready]);

  const position = view?.position;
  useEffect(() => {
    setWordsUp(true);
    const timer = setTimeout(() => setWordsUp(false), WORDS_MS);
    return () => clearTimeout(timer);
  }, [position]);

  const showControls = () => {
    setControlsUp(true);
    clearTimeout(controlsTimer.current);
    controlsTimer.current = setTimeout(() => setControlsUp(false), CONTROLS_MS);
  };

  const muted = view?.muted ?? false;
  const failed = view?.failed ?? false;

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
      if (key === 'ok' && onButton) return;
      event.preventDefault();
      if (key === 'back') stop();
      else if (key === 'left') player.current?.previous();
      else if (key === 'right') player.current?.next();
      else if (key === 'ok') {
        if (failed) player.current?.retry();
        else if (muted) player.current?.unmute();
        else player.current?.togglePause();
      }
      showControls();
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [playing, muted, failed, close, stop]);

  /** Gives the focus back, so that OK on the remote means pause again. */
  const control = (action: () => void) => () => {
    action();
    showControls();
    root.current?.focus();
  };

  const buttonsUp = controlsUp || (view?.paused ?? false);
  const wordsShown = view !== null && (view.shows !== 'video' || wordsUp || buttonsUp);

  return (
    <div
      ref={root}
      role="dialog"
      aria-modal="true"
      aria-label="スライドショー"
      tabIndex={-1}
      className={`ss ${playing && !buttonsUp ? 'ss-still-hands' : ''}`}
    >
      {/* Always here, so that the tap on the start button finds the video elements. */}
      <div
        className="ss-stage"
        onClick={playing ? showControls : undefined}
        onPointerMove={playing ? showControls : undefined}
      >
        {([0, 1] as const).map((d) => {
          const shows = view?.deck === d ? view.shows : null;
          return (
            <div key={d} className={`ss-deck ${shows ? 'ss-on' : ''}`} data-shows={shows}>
              <canvas
                className="ss-backdrop"
                ref={(el) => void (decks.current[d].backdrop = el ?? undefined)}
              />
              <img
                className="ss-still"
                alt=""
                ref={(el) => void (decks.current[d].still = el ?? undefined)}
              />
              <img
                className="ss-photo"
                alt=""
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
          );
        })}
      </div>

      {view?.waiting && !view.failed && (
        <p key={view.position} className="ss-waiting" role="status">
          {view.item.type === 'video' ? '動画' : '写真'}を読み込み中です
        </p>
      )}

      {view && !view.failed && (
        <div className={`ss-words ${wordsShown ? '' : 'ss-away'}`} aria-live="off">
          <p className="ss-day">{dayLabel(view.item.day)}</p>
          {view.item.caption && <p className="ss-caption">{view.item.caption}</p>}
          {view.unplayable && (
            <p className="ss-hint">この動画は、この画面では再生できません</p>
          )}
        </div>
      )}

      {view?.muted && !view.failed && (
        <button
          type="button"
          className="ss-button ss-sound"
          onClick={control(() => player.current?.unmute())}
        >
          <Icon name="volume_off" />
          <span>音を出す</span>
        </button>
      )}

      {view && !view.failed && (
        <div className={`ss-controls ${buttonsUp ? '' : 'ss-away'}`}>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.previous())}
          >
            <Icon name="skip_previous" filled />
            <span>前へ</span>
          </button>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.togglePause())}
          >
            <Icon name={view.paused ? 'play_arrow' : 'pause'} filled />
            <span>{view.paused ? '再生' : '一時停止'}</span>
          </button>
          <button
            type="button"
            className="ss-button"
            onClick={control(() => player.current?.next())}
          >
            <Icon name="skip_next" filled />
            <span>次へ</span>
          </button>
          <button type="button" className="ss-button" onClick={stop}>
            <Icon name="close" />
            <span>終わる</span>
          </button>
          <span className="ss-position">
            {view.position} / {view.total}
          </span>
        </div>
      )}

      {view?.failed && (
        <div className="ss-message" role="alert">
          <p>写真や動画を読み込めませんでした。通信状況を確認してください。</p>
          <div className="ss-row">
            <button
              type="button"
              className="ss-button"
              onClick={control(() => player.current?.retry())}
            >
              もう一度
            </button>
            <button type="button" className="ss-button" onClick={stop}>
              終わる
            </button>
          </div>
        </div>
      )}

      {!playing && (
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
        <h2>スライドショー</h2>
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
            <h3 id="ss-how">流し方</h3>
            <div className="ss-row" role="group" aria-labelledby="ss-how" data-row>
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
