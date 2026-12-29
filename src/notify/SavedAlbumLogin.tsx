import { useState, type FormEvent } from 'react';
import { numberInSafari } from './memory';
import { pushApi } from './push';

const TEXT = 'text-[17px] leading-7 text-light-on-surface text-pretty';

/**
 * Signs in the album on an iPhone's home screen. LINE's login would come back to Safari instead,
 * so Safari shows a number to type in here.
 */
export function SavedAlbumLogin({ onSignedIn }: { onSignedIn: () => void }) {
  const [number, setNumber] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await pushApi.redeemNumber(toDigits(number));
      onSignedIn();
    } catch (err) {
      setError(err instanceof Error ? err.message : '番号を確認できませんでした。');
      setBusy(false);
    }
  };

  return (
    <form onSubmit={(event) => void handleSubmit(event)} className="flex flex-col gap-gutter-lg">
      <h2 className="text-[22px] leading-8 font-semibold text-light-on-surface">
        番号を入れてください
      </h2>
      <p className={TEXT}>
        まず「番号を見る」を押します。別の画面に出る6つの数字を覚えて、ここに戻ってください。
      </p>
      <a
        href={numberInSafari()}
        className="min-h-14 rounded-full border-2 border-light-primary text-light-primary text-[19px] font-semibold flex items-center justify-center"
      >
        番号を見る
      </a>
      <label className="flex flex-col gap-gutter-sm">
        <span className={TEXT}>6つの数字</span>
        <input
          type="text"
          inputMode="numeric"
          autoComplete="off"
          value={number}
          onChange={(event) => setNumber(event.target.value)}
          className="w-full rounded-md border-2 border-light-outline bg-light-surface-container-lowest px-gutter-md py-gutter-md text-center font-mono text-[32px] tracking-[0.12em] text-light-on-surface focus:border-light-primary focus:outline-none"
        />
      </label>
      {error && (
        <p role="alert" className="text-[17px] leading-7 text-light-error">
          {error}
        </p>
      )}
      <button
        type="submit"
        disabled={busy || toDigits(number).length !== 6}
        className="min-h-14 rounded-full bg-light-primary text-light-on-primary text-[19px] font-semibold disabled:opacity-50"
      >
        {busy ? 'お待ちください…' : 'アルバムを開く'}
      </button>
      <p className="text-[15px] leading-6 text-light-on-surface-variant">
        「番号を見る」で何も開かないときは、Safariでアルバムを開き、通知の画面の「番号を出す」を押してください。
      </p>
    </form>
  );
}

/** Japanese keyboards may type full-width digits, and the number is shown with a gap. */
export function toDigits(typed: string): string {
  return typed.normalize('NFKC').replace(/\D/g, '');
}
