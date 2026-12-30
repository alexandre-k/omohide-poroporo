import { useCallback, useEffect, useState } from 'react';
import { api, changeError, type DirectReaders, type DirectReading } from '../api/client';
import { useBytesFromDrive } from '../direct/device';
import { bytesLabel } from '../utils/bytes';
import { SegmentedControl } from './SegmentedControl';

const READERS: ReadonlyArray<{ id: DirectReaders; label: string }> = [
  { id: 'off', label: '使わない' },
  { id: 'owners', label: 'オーナーだけ' },
  { id: 'everyone', label: '家族みんな' },
];

/** For owners, and only once the server has the key of a view-only Google account. */
export function DirectReadingSection() {
  const [status, setStatus] = useState<DirectReading | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const loaded = useBytesFromDrive();

  useEffect(() => {
    void api.getDirectReading().then(setStatus).catch(() => undefined);
  }, []);

  const change = useCallback(async (readers: DirectReaders) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await api.updateDirectReading(readers));
    } catch (err) {
      setError(
        changeError(
          err,
          'Googleの閲覧専用アカウントを使えませんでした。サーバーの設定を確認して、もう一度お試しください。',
        ),
      );
    } finally {
      setBusy(false);
    }
  }, []);

  if (!status?.available) return null;
  return (
    <DirectReadingPanel
      status={status}
      loaded={loaded}
      busy={busy}
      error={error}
      onChange={(readers) => void change(readers)}
    />
  );
}

interface DirectReadingPanelProps {
  status: Extract<DirectReading, { available: true }>;
  /** Bytes that this device got straight from Google Drive. */
  loaded: number;
  busy: boolean;
  error: string | null;
  onChange: (readers: DirectReaders) => void;
}

export function DirectReadingPanel({
  status,
  loaded,
  busy,
  error,
  onChange,
}: DirectReadingPanelProps) {
  const { allowed_for, ready } = status;
  return (
    <section className="flex flex-col gap-gutter-md" aria-labelledby="direct-reading-heading">
      <div className="flex flex-col gap-gutter-xs">
        <h2
          id="direct-reading-heading"
          className="font-headline text-headline-md text-light-on-surface"
        >
          Googleドライブから直接読み込む
        </h2>
        <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
          動画と元の画質の写真を、サーバーを通さずに読み込みます。届くのは暗号化されたままのファイルで、開けるのはログインした家族の端末だけです。うまくいかないときは、自動でサーバーから読み込みます。
        </p>
      </div>
      <fieldset disabled={busy} className="flex flex-col items-start gap-gutter-sm">
        <SegmentedControl
          label="直接読み込む人"
          options={READERS}
          value={allowed_for}
          onChange={(readers) => {
            if (readers !== allowed_for) onChange(readers);
          }}
        />
      </fieldset>
      {allowed_for !== 'off' && (
        <p
          role="status"
          className="font-body text-body-sm text-light-on-surface-variant text-pretty tabular-nums"
        >
          {!ready
            ? '写真・動画がすべて暗号化されると、自動で始まります。それまではサーバーから読み込みます。'
            : loaded > 0
              ? `この端末では、アルバムを開いてから${bytesLabel(loaded)}を直接読み込みました。`
              : 'アルバムを開き直した端末から始まります。初めて見る動画は、1回目だけサーバーから読み込みます。'}
        </p>
      )}
      {error && (
        <p role="alert" className="font-body text-body-sm text-light-error text-pretty">
          {error}
        </p>
      )}
    </section>
  );
}
