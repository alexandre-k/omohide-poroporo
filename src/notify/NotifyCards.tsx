import { useState } from 'react';
import { Icon } from '../components/Icon';
import type { Notify } from './useNotify';

const CARD =
  'p-gutter-lg flex flex-col gap-gutter-md bg-light-surface-container-low border border-light-outline-variant rounded-md animate-surface-enter';
const START =
  'min-h-12 px-gutter-xl rounded-full bg-light-primary text-light-on-primary text-[17px] font-semibold';
const QUIET = 'min-h-12 px-gutter-md text-[16px] text-light-on-surface-variant';

/** Above the photos, until it is accepted or closed once. */
export function NotifyInvitation({ notify }: { notify: Notify | null }) {
  if (!notify?.invited) return null;
  return (
    <section aria-label="お知らせのご案内" className={`mb-gutter-xl ${CARD}`}>
      <p className="flex items-center gap-gutter-sm text-[18px] leading-7 text-light-on-surface">
        <Icon name="notifications" size={26} className="text-light-primary" />
        新しい写真が届いたら、すぐにお知らせしましょうか？
      </p>
      <div className="flex items-center gap-gutter-sm">
        <button type="button" onClick={() => notify.open('guide')} className={START}>
          はい、お願いします
        </button>
        <button type="button" onClick={notify.decline} className={QUIET}>
          いいえ
        </button>
      </div>
    </section>
  );
}

/** On the notifications screen, where it can always be found again. */
export function NotifySetting({ notify }: { notify: Notify | null }) {
  const [busy, setBusy] = useState(false);
  if (!notify || notify.place.kind === 'none') return null;

  const { state } = notify;
  const handleStop = async () => {
    setBusy(true);
    // Without a connection it simply stays on.
    await notify.stop().catch(() => undefined);
    setBusy(false);
  };
  return (
    <section aria-label="アルバムからのお知らせ" className={`mb-gutter-xl ${CARD}`}>
      <p className="flex items-center gap-gutter-sm text-[17px] leading-7 text-light-on-surface">
        <Icon
          name={state === 'on' ? 'notifications_active' : 'notifications'}
          size={24}
          filled={state === 'on'}
          className="text-light-primary"
        />
        {state === 'on'
          ? '新しい写真や動画を、ここにお知らせしています。'
          : '新しい写真や動画を、アルバムのお知らせで受け取れます。'}
      </p>
      <div className="flex items-center flex-wrap gap-gutter-sm">
        {state === 'on' ? (
          <button type="button" disabled={busy} onClick={() => void handleStop()} className={QUIET}>
            お知らせを止める
          </button>
        ) : (
          <button type="button" onClick={() => notify.open('guide')} className={START}>
            はじめる
          </button>
        )}
        {notify.place.kind === 'save' && (
          <button type="button" onClick={() => notify.open('number')} className={QUIET}>
            番号を出す
          </button>
        )}
      </div>
    </section>
  );
}
