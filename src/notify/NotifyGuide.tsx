import { useEffect, useState, type ReactNode } from 'react';
import { Icon } from '../components/Icon';
import { TopDialog } from '../components/TopDialog';
import { OUTSIDE_LINE } from './memory';
import {
  AlbumIcon,
  PermissionPicture,
  PointToButton,
  ShareGlyph,
  saveSteps,
} from './pictures';
import type { SaveVia } from './place';
import { pushApi } from './push';
import type { Notify } from './useNotify';

const HEADING_ID = 'notify-heading';
const TEXT = 'text-[18px] leading-8 text-light-on-surface text-pretty';
const BIG_BUTTON =
  'w-full min-h-16 px-gutter-lg py-gutter-md rounded-full bg-light-primary text-light-on-primary text-[20px] leading-7 font-semibold text-center flex items-center justify-center disabled:opacity-60 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-light-primary/40';
const LINK_BUTTON =
  'self-center min-h-12 px-gutter-lg text-[17px] text-light-primary underline underline-offset-4';

/** Fills the screen with the one thing to do next, where the album is open now. */
export function NotifyGuide({ notify }: { notify: Notify }) {
  if (!notify.view) return null;
  return (
    <TopDialog labelledBy={HEADING_ID} onClose={notify.close}>
      <div className="self-stretch w-full max-w-md bg-light-surface rounded-lg overflow-y-auto overscroll-contain flex flex-col">
        <div className="relative z-10 flex justify-end px-gutter-sm pt-gutter-sm shrink-0">
          <button
            type="button"
            onClick={notify.close}
            className="inline-flex items-center gap-gutter-xs min-h-11 px-gutter-md text-[16px] text-light-on-surface-variant"
          >
            <Icon name="close" size={22} />
            とじる
          </button>
        </div>
        {/* The heading shares the line with the close button: on an iPhone every line counts. */}
        <div className="-mt-10 flex flex-col gap-gutter-md px-gutter-lg pb-24">
          {notify.view === 'number' ? <NumberStep /> : <NextStep notify={notify} />}
        </div>
      </div>
    </TopDialog>
  );
}

function Heading({ children }: { children: ReactNode }) {
  return (
    <h2
      id={HEADING_ID}
      className="pr-20 font-headline text-headline-md text-light-on-surface text-balance"
    >
      {children}
    </h2>
  );
}

function NextStep({ notify }: { notify: Notify }) {
  const { place, state } = notify;
  const onApple = place.kind === 'here' && place.onApple;
  if (state === 'on') return <DoneStep onApple={onApple} onClose={notify.close} />;
  if (state === 'blocked') return <BlockedStep onApple={onApple} />;
  switch (place.kind) {
    case 'line':
      return <LeaveLineStep />;
    case 'save':
      return <SaveStep via={place.via} onNumber={() => notify.open('number')} />;
    case 'here':
      return <AllowStep allow={notify.allow} onApple={onApple} />;
    case 'none':
      return null;
  }
}

function LeaveLineStep() {
  return (
    <>
      <Heading>まず、アルバムを開きなおします</Heading>
      <p className={TEXT}>下のボタンを押すと、LINEとは別の画面でアルバムが開きます。</p>
      <p className={TEXT}>
        「LINEでログイン」と出たら、それも押してください。つづきは、そこでご案内します。
      </p>
      <a href={OUTSIDE_LINE} className={BIG_BUTTON}>
        開きなおす
      </a>
    </>
  );
}

function SaveStep({ via, onNumber }: { via: SaveVia; onNumber: () => void }) {
  const hasOwnShareButton = via === 'page-menu' || via === 'more';
  return (
    <>
      <Heading>上から順に押してください</Heading>
      <ol className="flex flex-col gap-gutter-md">
        {saveSteps(via).map(({ picture, text, hint }, index) => (
          <li key={index} className="flex items-center gap-gutter-md">
            <span className="shrink-0 w-8 h-8 rounded-full bg-light-primary text-light-on-primary text-[18px] font-semibold inline-flex items-center justify-center">
              {index + 1}
            </span>
            <span className="min-w-0 flex-1 text-[17px] leading-6 text-light-on-surface">
              <span className="flex items-center gap-gutter-sm">
                <span className="shrink-0">{picture}</span>
                <span className="min-w-0 text-pretty">{text}</span>
              </span>
              {hint && <span className="text-[15px]">{hint}</span>}
            </span>
          </li>
        ))}
      </ol>
      <div className="flex items-center gap-gutter-lg p-gutter-md rounded-md bg-light-surface-container-low">
        <AlbumIcon />
        <p className={TEXT}>
          終わったら、ホーム画面にできたこの絵を押します。つづきは、そこでご案内します。
        </p>
      </div>
      {hasOwnShareButton && (
        <p className="flex items-center flex-wrap gap-x-gutter-xs text-[16px] leading-7 text-light-on-surface-variant">
          1のボタンが見つからず、
          <ShareGlyph size={22} />
          が見えるときは、それが「共有」です。
        </p>
      )}
      <button type="button" onClick={onNumber} className={LINK_BUTTON}>
        「番号を入れてください」と出たとき
      </button>
      <PointToButton via={via} />
    </>
  );
}

interface AllowStepProps {
  allow: Notify['allow'];
  onApple: boolean;
}

function AllowStep({ allow, onApple }: AllowStepProps) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const handleAllow = async () => {
    setBusy(true);
    setFailed(false);
    try {
      await allow?.();
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Heading>新しい写真が届いたら、お知らせします</Heading>
      <p className={TEXT}>下のボタンを押すと、確認の画面が出ます。「許可」を押してください。</p>
      {onApple && <PermissionPicture />}
      {failed && (
        <p role="alert" className={`${TEXT} text-light-error`}>
          うまくいきませんでした。もう一度押してください。
        </p>
      )}
      <button
        type="button"
        disabled={!allow || busy}
        onClick={() => void handleAllow()}
        className={BIG_BUTTON}
      >
        {busy ? 'お待ちください…' : 'お知らせを受け取る'}
      </button>
    </>
  );
}

function DoneStep({ onApple, onClose }: { onApple: boolean; onClose: () => void }) {
  return (
    <>
      <Heading>できました！</Heading>
      <p className={TEXT}>
        新しい写真や動画が届くと、お知らせが出ます。いま、ためしに1通お送りしました。
      </p>
      {onApple && (
        <div className="flex items-center gap-gutter-lg p-gutter-md rounded-md bg-light-surface-container-low">
          <AlbumIcon />
          <p className={TEXT}>これからは、ホーム画面のこの絵から見られます。</p>
        </div>
      )}
      <button type="button" onClick={onClose} className={BIG_BUTTON}>
        アルバムを見る
      </button>
    </>
  );
}

function BlockedStep({ onApple }: { onApple: boolean }) {
  if (!onApple) {
    return (
      <>
        <Heading>お知らせが止まっています</Heading>
        <p className={TEXT}>
          ブラウザの設定で、このアルバムの「通知」を許可してから、もう一度開いてください。
        </p>
      </>
    );
  }
  return (
    <>
      <Heading>お知らせが止まっています</Heading>
      <p className={TEXT}>受け取るには、次の順に押してください。</p>
      <ol className={`${TEXT} list-decimal pl-gutter-xl flex flex-col gap-gutter-sm`}>
        <li>ホーム画面の「設定」</li>
        <li>「通知」</li>
        <li>「おもひで」</li>
        <li>「通知を許可」を緑色にする</li>
      </ol>
      <p className={TEXT}>そのあと、もう一度アルバムを開いてください。</p>
    </>
  );
}

function NumberStep() {
  const [number, setNumber] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let current = true;
    pushApi
      .getNumber()
      .then((loaded) => current && setNumber(loaded.number))
      .catch(() => current && setFailed(true));
    return () => {
      current = false;
    };
  }, []);
  return (
    <>
      <Heading>この番号を入れてください</Heading>
      <p
        aria-live="polite"
        className="py-gutter-lg rounded-md bg-light-surface-container-low text-center font-mono text-[44px] leading-none tracking-[0.12em] text-light-on-surface tabular-nums"
      >
        {number ? `${number.slice(0, 3)} ${number.slice(3)}` : failed ? '―' : '…'}
      </p>
      {failed ? (
        <p role="alert" className={TEXT}>
          番号を出せませんでした。とじて、もう一度お試しください。
        </p>
      ) : (
        <div className="flex items-center gap-gutter-lg">
          <AlbumIcon />
          <p className={TEXT}>
            ホーム画面のこの絵からアルバムを開いて、番号を入れます。10分間使えます。
          </p>
        </div>
      )}
      <p className="text-[16px] leading-7 text-light-on-surface-variant">
        この番号があると、あなたとしてアルバムに入れます。ほかの人には教えないでください。
      </p>
    </>
  );
}
