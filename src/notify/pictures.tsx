import type { ReactNode } from 'react';
import type { SaveVia } from './place';

// Drawn after Apple's iPhone guides for iOS 18, 26 and 27. The colors are the iPhone's, not the
// album's, so that people recognize what they have to look for.

interface GlyphProps {
  size?: number;
}

function Glyph({ size = 26, children }: GlyphProps & { children: ReactNode }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

export function ShareGlyph(props: GlyphProps) {
  return (
    <Glyph {...props}>
      <path d="M8.5 9H6v12h12V9h-2.5M12 15V2.5M8.5 6 12 2.5 15.5 6" />
    </Glyph>
  );
}

function PageMenuGlyph(props: GlyphProps) {
  return (
    <Glyph {...props}>
      <path d="M3 6h18M3 12h18M3 18h11" />
    </Glyph>
  );
}

function MoreGlyph(props: GlyphProps) {
  return (
    <Glyph {...props}>
      <path strokeWidth="3.4" d="M5 12h.01M12 12h.01M19 12h.01" />
    </Glyph>
  );
}

function AddGlyph(props: GlyphProps) {
  return (
    <Glyph {...props}>
      <rect x="3.5" y="3.5" width="17" height="17" rx="4" />
      <path d="M12 8v8M8 12h8" />
    </Glyph>
  );
}

const FIRST_BUTTON: Record<SaveVia, { glyph: ReactNode; where: string }> = {
  'page-menu': { glyph: <PageMenuGlyph />, where: '画面の左下にある' },
  more: { glyph: <MoreGlyph />, where: '画面の右下にある' },
  'share-bottom': { glyph: <ShareGlyph />, where: '画面のいちばん下にある' },
  'share-top': { glyph: <ShareGlyph />, where: '画面の右上にある' },
};

function RoundButton({ children }: { children: ReactNode }) {
  return (
    <span className="inline-flex items-center justify-center w-12 h-12 rounded-full bg-[#EFEFF4] text-[#1C1C1E] border border-[#D1D1D6]">
      {children}
    </span>
  );
}

/** A line of the iPhone's own menu. */
function MenuLine({ glyph, label }: { glyph: ReactNode; label: string }) {
  return (
    <span className="inline-flex items-center gap-gutter-sm px-gutter-md h-12 rounded-md bg-[#EFEFF4] text-[#1C1C1E] border border-[#D1D1D6] text-[17px] font-semibold whitespace-nowrap">
      {glyph}
      {label}
    </span>
  );
}

export interface SaveStep {
  picture: ReactNode;
  text: string;
  hint?: string;
}

/** What to press, in order. Everything is on one screen, because the iPhone's menu covers the rest. */
export function saveSteps(via: SaveVia): SaveStep[] {
  const { glyph, where } = FIRST_BUTTON[via];
  const steps: SaveStep[] = [
    { picture: <RoundButton>{glyph}</RoundButton>, text: `${where}、このボタンを押す` },
  ];
  if (via === 'page-menu' || via === 'more') {
    steps.push({ picture: <MenuLine glyph={<ShareGlyph />} label="共有" />, text: 'を押す' });
  }
  steps.push(
    {
      picture: <MenuLine glyph={<AddGlyph />} label="ホーム画面に追加" />,
      text: 'を押す',
      hint: '見えないときは、下へ動かします',
    },
    {
      picture: (
        <span className="inline-flex items-center px-gutter-lg h-12 rounded-full bg-[#007AFF] text-white text-[17px] font-semibold">
          追加
        </span>
      ),
      text: 'を押す（右上にあります）',
    },
  );
  return steps;
}

/** Bounces next to the button of the first step, where the browser has it. */
export function PointToButton({ via }: { via: SaveVia }) {
  if (via === 'share-top') return null;
  const left = { 'page-menu': '27%', more: '88%', 'share-bottom': '50%' }[via];
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 32"
      width="42"
      height="56"
      className="notify-pointer fixed bottom-gutter-sm -translate-x-1/2 text-light-primary"
      style={{ left }}
      fill="currentColor"
    >
      <path d="M9 0h6v17h7L12 32 2 17h7z" />
    </svg>
  );
}

export function AlbumIcon({ size = 64 }: GlyphProps) {
  return (
    <span className="shrink-0 inline-flex flex-col items-center gap-gutter-xs whitespace-nowrap">
      <img
        src="/apple-touch-icon.png"
        alt=""
        width={size}
        height={size}
        className="shadow-sm"
        style={{ borderRadius: size * 0.225 }}
      />
      <span className="text-[13px] leading-4 text-light-on-surface">おもひで</span>
    </span>
  );
}

/** The question that the iPhone asks next, with the right answer marked. */
export function PermissionPicture() {
  return (
    <div
      aria-hidden="true"
      className="w-full max-w-[280px] mx-auto rounded-[22px] bg-[#F2F2F7] text-[#1C1C1E] border border-[#D1D1D6] p-gutter-lg flex flex-col gap-gutter-md"
    >
      <p className="text-[16px] leading-6 font-semibold text-center">
        “おもひで”は通知を送信します。よろしいですか？
      </p>
      <div className="grid grid-cols-2 gap-gutter-sm text-[16px] text-center">
        <span className="py-gutter-sm rounded-full bg-[#E3E3E8] opacity-60">許可しない</span>
        <span className="py-gutter-sm rounded-full bg-[#E3E3E8] font-semibold text-[#007AFF] ring-4 ring-light-primary">
          許可
        </span>
      </div>
    </div>
  );
}
