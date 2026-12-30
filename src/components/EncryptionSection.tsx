import { useCallback, useEffect, useState } from 'react';
import { api, changeError, type Encryption } from '../api/client';
import { Dialog } from './Dialog';
import { EncryptionCheckSection } from './EncryptionCheckSection';
import { Switch } from './Switch';

const REFRESH_MS = 10_000;

const TROUBLE = {
  space:
    'Googleドライブの空き容量が足りないため、お休みしています。空きができると、自動で続きを始めます。',
  drive: 'Googleドライブとうまくつながりません。しばらくすると、自動でもう一度試します。',
};

const KEY_CHANGE = {
  running: '新しい鍵に切り替えています。終わるまで、古い鍵は消さないでください。',
  done: '新しい鍵への切り替えが終わりました。古い鍵は、サーバーから消してかまいません。',
};

/** For owners, and only once the server has a key: everybody else has one thing less to wonder about. */
export function EncryptionSection() {
  const [status, setStatus] = useState<Encryption | null>(null);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const working = status?.available && (status.converting || status.key_change === 'running');

  useEffect(() => {
    // Without an answer nothing is shown, or the last one stays.
    void api.getEncryption().then(setStatus).catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!working) return;
    const timer = setInterval(() => {
      if (document.hidden) return;
      void api.getEncryption().then(setStatus).catch(() => undefined);
    }, REFRESH_MS);
    return () => clearInterval(timer);
  }, [working]);

  const change = useCallback(async (what: { enabled?: boolean; converting?: boolean }) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await api.updateEncryption(what));
      setAsking(false);
    } catch (err) {
      setError(changeError(err, '変更できませんでした。もう一度お試しください。'));
    } finally {
      setBusy(false);
    }
  }, []);

  if (!status?.available) return null;
  return (
    <>
      <EncryptionPanel
        status={status}
        busy={busy}
        error={asking ? null : error}
        onToggle={() => (status.enabled ? void change({ enabled: false }) : setAsking(true))}
        onConvert={(on) => void change({ converting: on })}
      />
      <EncryptionCheckSection />
      {asking && (
        <TurnOnDialog
          keyName={status.key}
          busy={busy}
          error={error}
          onClose={() => setAsking(false)}
          onConfirm={() => void change({ enabled: true })}
        />
      )}
    </>
  );
}

interface EncryptionPanelProps {
  status: Extract<Encryption, { available: true }>;
  busy: boolean;
  error: string | null;
  onToggle: () => void;
  onConvert: (on: boolean) => void;
}

export function EncryptionPanel({ status, busy, error, onToggle, onConvert }: EncryptionPanelProps) {
  const { enabled, converting, left, total, trouble } = status;
  const keyChange = status.key_change && KEY_CHANGE[status.key_change];
  const older =
    left > 0 || converting
      ? enabled
        ? `これまでの写真・動画も、自動で少しずつ暗号化しています。あと${left}件です。この画面を閉じても続きます。`
        : converting
          ? `これまでの写真・動画を元の形に戻しています。あと${left}件です。この画面を閉じても続きます。`
          : `${left}件は暗号化されたままです。アルバムではいつもどおり見られますが、鍵はなくさないでください。`
      : enabled && total > 0
        ? 'アルバムの写真・動画は、すべて暗号化されています。'
        : null;

  return (
    <section className="flex flex-col gap-gutter-md" aria-labelledby="encryption-heading">
      <div className="flex flex-col gap-gutter-xs">
        <h2 id="encryption-heading" className="font-headline text-headline-md text-light-on-surface">
          Googleドライブの暗号化
        </h2>
        <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
          オンにすると、写真・動画と毎晩のバックアップは、Googleにも中身が見えない形で保存されます。見られるのはこのアルバムだけになり、Googleドライブのアプリでは開けません。
        </p>
      </div>

      <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md divide-y divide-light-outline-variant shadow-sm">
        <div className="px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md">
          <span className="font-title text-title-sm text-light-on-surface">
            写真・動画を暗号化
          </span>
          <Switch
            checked={enabled}
            label="写真・動画を暗号化"
            disabled={busy}
            onToggle={onToggle}
          />
        </div>

        {older && (
          <div className="px-gutter-lg py-gutter-md flex flex-col items-start gap-gutter-sm font-body text-body-sm text-light-on-surface-variant text-pretty">
            <p aria-live="polite" className="tabular-nums">
              {older}
            </p>
            {converting && trouble && <p>{TROUBLE[trouble]}</p>}
            {left > 0 && (enabled || !converting) && (
              <p>
                元のファイルはGoogleドライブのゴミ箱に30日間残り、そのあいだは容量も使います。早く消したいときは、ゴミ箱を空にしてください。
              </p>
            )}
            {!enabled && (
              <button
                type="button"
                disabled={busy}
                onClick={() => onConvert(!converting)}
                className="h-11 px-gutter-lg rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant font-label text-label-md hover:border-light-primary disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                {converting ? '止める' : '元の形に戻す'}
              </button>
            )}
          </div>
        )}

        {keyChange && (
          <p
            role="status"
            className="px-gutter-lg py-gutter-md font-body text-body-sm text-light-on-surface-variant text-pretty"
          >
            {keyChange}
          </p>
        )}
      </div>

      {error && (
        <p role="alert" className="font-body text-body-sm text-light-error text-pretty">
          {error}
        </p>
      )}
    </section>
  );
}

interface TurnOnDialogProps {
  keyName: string;
  busy: boolean;
  error: string | null;
  onClose: () => void;
  onConfirm: () => void;
}

/** Without the key nobody can ever open the files again, so the copy is asked for first. */
function TurnOnDialog({ keyName, busy, error, onClose, onConfirm }: TurnOnDialogProps) {
  return (
    <Dialog titleId="encryption-title" busy={busy} onClose={onClose}>
      <h2
        id="encryption-title"
        className="font-headline text-headline-sm text-light-on-surface text-pretty"
      >
        鍵の控えはありますか？
      </h2>
      <div className="flex flex-col gap-gutter-sm font-body text-body-md text-light-on-surface-variant text-pretty">
        <p>
          鍵をなくすと、暗号化した写真・動画は二度と見られません。パスワード管理アプリなど、サーバーとは別の場所に控えがあることを、先に確かめてください。
        </p>
        <p>控えの公開鍵（public key）がこれと同じなら、正しい控えです。</p>
        <p className="font-mono text-mono-sm break-all text-light-on-surface">{keyName}</p>
        <p>
          これまでの写真・動画も、少しずつ自動で暗号化します。元のファイルはGoogleドライブのゴミ箱に30日間残り、そのあいだは容量も使います。
        </p>
      </div>
      {error && (
        <p role="alert" className="font-body text-body-md text-light-error text-pretty">
          {error}
        </p>
      )}
      <div className="flex gap-gutter-sm">
        <button
          type="button"
          data-autofocus
          disabled={busy}
          onClick={onClose}
          className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:border-light-primary disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          キャンセル
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={onConfirm}
          className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-60 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
        >
          控えがあるのでオンにする
        </button>
      </div>
    </Dialog>
  );
}
