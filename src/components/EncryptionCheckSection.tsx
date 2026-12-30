import { useCallback, useEffect, useState } from 'react';
import { api, changeError, type EncryptionCheck } from '../api/client';

const REFRESH_MS = 5_000;
const GUIDE_URL =
  'https://github.com/alexandre-k/omohide-poroporo/blob/main/docs/encryption.md#checking-that-it-works';

export type Answer = 'yes' | 'no' | 'unknown' | 'running';
interface Finding {
  question: string;
  answer: Answer;
  /** One thought each. */
  details: string[];
}

const ANSWERS: Record<Answer, string> = {
  yes: 'はい',
  no: 'いいえ',
  unknown: 'まだわかりません',
  running: '確認中',
};

const REPAIRED_TONIGHT =
  '次の夜のバックアップのときに、サーバーが自動で直します。明日もう一度確かめてください。';

const KEYS = {
  missing: `アルバムの鍵のファイル（album-keys.age）が、Googleドライブに見つかりません。${REPAIRED_TONIGHT}`,
  does_not_open: `Googleドライブにあるアルバムの鍵のファイル（album-keys.age）が開けません。${REPAIRED_TONIGHT}`,
  incomplete: `Googleドライブにあるアルバムの鍵のファイル（album-keys.age）に、足りない鍵があります。${REPAIRED_TONIGHT}`,
  database_differs: `サーバーが持っているアルバムの鍵の控えに、問題があります。${REPAIRED_TONIGHT}`,
};

const BAD_FILE = {
  missing: 'Googleドライブに見つかりません',
  in_trash: 'Googleドライブのゴミ箱に入っています。30日以内に戻してください',
  damaged: '壊れているか、途中で切れています',
  other_key: 'アルバムにない鍵で暗号化されています',
  other_file: '別のファイルに入れ替わっているか、先頭が壊れています',
  differs: '開けますが、元のファイルと違います',
};

const dayOf = new Intl.DateTimeFormat('ja-JP', {
  timeZone: 'Asia/Tokyo',
  year: 'numeric',
  month: 'long',
  day: 'numeric',
});
const timeOf = new Intl.DateTimeFormat('ja-JP', {
  timeZone: 'Asia/Tokyo',
  month: 'long',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
});

function keysFinding({ keys }: EncryptionCheck): Finding {
  const question = '鍵は合っていますか';
  if (!keys) return { question, answer: 'running', details: [] };
  if (keys === 'ok') {
    return {
      question,
      answer: 'yes',
      details: ['サーバーの鍵で、Googleドライブとサーバーの両方にあるアルバムの鍵が開きました。'],
    };
  }
  if (keys === 'not_used') {
    const details = ['まだ何も暗号化していないため、鍵は使われていません。'];
    return { question, answer: 'unknown', details };
  }
  return { question, answer: 'no', details: [KEYS[keys]] };
}

function recoveryFinding({ keys, files, finished_at }: EncryptionCheck): Finding {
  const question = 'アルバムがなくなっても開けますか';
  const opened = files.same + files.opens;
  if (keys && !['ok', 'not_used', 'database_differs'].includes(keys)) {
    return {
      question,
      answer: 'no',
      details: ['Googleドライブにあるアルバムの鍵が使えないため、今はファイルだけでは開けません。'],
    };
  }
  if (files.bad > 0) {
    return { question, answer: 'no', details: [`問題のあるファイルが${files.bad}件あります。`] };
  }
  if (!finished_at) return { question, answer: 'running', details: [] };
  if (keys === 'not_used') {
    const details = ['まだ何も暗号化していないため、どのファイルもそのまま開けます。'];
    return { question, answer: 'yes', details };
  }
  if (opened === 0) {
    return { question, answer: 'unknown', details: ['確かめたファイルがありません。'] };
  }
  return {
    question,
    answer: files.unread > 0 ? 'unknown' : 'yes',
    details: [
      `サーバーの記録を使わず、Googleドライブの鍵とファイルだけで${opened}件が開きました。`,
      'パスワード管理アプリなどにある鍵の控えが正しいかは、ここではわかりません。下の方法で、パソコンで確かめてください。',
    ],
  };
}

function backupFinding({ backup, backup_day }: EncryptionCheck): Finding {
  const question = 'バックアップは使えますか';
  if (!backup) return { question, answer: 'running', details: [] };
  const day = backup_day ? dayOf.format(new Date(`${backup_day}T03:00:00+09:00`)) : '';
  if (backup === 'ok') {
    return {
      question,
      answer: 'yes',
      details: [`${day}のバックアップが開き、家族・投稿・鍵がそろっていました。`],
    };
  }
  const details = {
    missing: 'バックアップが見つかりません。',
    old: `最後のバックアップは${day}のものです。中身に問題はありませんが、そのあとのものがありません。`,
    does_not_open: `${day}のバックアップが、アルバムの鍵で開けません。`,
    damaged: `${day}のバックアップが壊れています。`,
    incomplete: `${day}のバックアップは開けますが、元に戻すのに必要なものが足りません。`,
  }[backup];
  return { question, answer: 'no', details: [details] };
}

function filesFinding({ files, finished_at, everything }: EncryptionCheck): Finding {
  const question = '写真・動画は元のままですか';
  const { same, opens, not_encrypted, unread, bad, left } = files;
  const details: string[] = [];
  if (same > 0) details.push(`${same}件は、元のファイルと1バイトも違いませんでした。`);
  if (opens > 0) {
    details.push(
      `${opens}件は最後まで開けましたが、元のファイルの記録がないため、同じかどうかはわかりません。`,
    );
  }
  if (not_encrypted > 0) {
    details.push(
      `${not_encrypted}件はまだ暗号化していないため、Googleドライブにあることだけ確かめました。`,
    );
  }
  if (unread > 0) details.push(`${unread}件は、Googleドライブから読み込めませんでした。`);
  if (finished_at) {
    if (left > 0) details.push(`途中で止めたため、${left}件は確かめていません。`);
    else if (!everything && same + opens > 0) {
      details.push('一部だけを確かめました。残りは「すべて確かめる」で確かめられます。');
    } else if (files.total === 0) details.push('暗号化した写真・動画は、まだありません。');
  }
  const answer =
    bad > 0
      ? 'no'
      : !finished_at
        ? 'running'
        : same > 0 && opens + unread === 0
          ? 'yes'
          : 'unknown';
  return { question, answer, details };
}

export function findings(check: EncryptionCheck): Finding[] {
  return [keysFinding, recoveryFinding, backupFinding, filesFinding].map((find) => find(check));
}

/** For owners: whether the encryption can be relied on, found out by opening everything. */
export function EncryptionCheckSection() {
  const [check, setCheck] = useState<EncryptionCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const running = check !== null && check.finished_at === null;

  useEffect(() => {
    // Without an answer the last one stays.
    void api.getEncryptionCheck().then(setCheck).catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => {
      if (document.hidden) return;
      void api.getEncryptionCheck().then(setCheck).catch(() => undefined);
    }, REFRESH_MS);
    return () => clearInterval(timer);
  }, [running]);

  const run = useCallback(async (request: () => Promise<EncryptionCheck | null>) => {
    setBusy(true);
    setError(null);
    try {
      setCheck(await request());
    } catch (err) {
      setError(changeError(err, 'うまくいきませんでした。もう一度お試しください。'));
    } finally {
      setBusy(false);
    }
  }, []);

  return (
    <EncryptionCheckPanel
      check={check}
      busy={busy}
      error={error}
      onStart={(everything) => void run(() => api.startEncryptionCheck(everything))}
      onStop={() => void run(api.stopEncryptionCheck)}
    />
  );
}

interface EncryptionCheckPanelProps {
  check: EncryptionCheck | null;
  busy: boolean;
  error: string | null;
  onStart: (everything: boolean) => void;
  onStop: () => void;
}

export function EncryptionCheckPanel({
  check,
  busy,
  error,
  onStart,
  onStop,
}: EncryptionCheckPanelProps) {
  const running = check !== null && check.finished_at === null;
  const button =
    'h-11 px-gutter-lg rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant font-label text-label-md hover:border-light-primary disabled:opacity-45 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary';
  return (
    <section
      className="bg-light-surface-container-lowest border border-light-outline-variant rounded-md divide-y divide-light-outline-variant shadow-sm"
      aria-labelledby="encryption-check-heading"
    >
      <div className="px-gutter-lg py-gutter-md flex flex-col items-start gap-gutter-sm font-body text-body-sm text-light-on-surface-variant text-pretty">
        <h3
          id="encryption-check-heading"
          className="font-title text-title-sm text-light-on-surface"
        >
          きちんと守られているか確かめる
        </h3>
        <p>
          鍵、バックアップ、写真・動画を実際に開いて確かめます。見るだけで、何も変更しません。
        </p>
        {running ? (
          <>
            <p aria-live="polite" className="tabular-nums">
              {check.files.total > 0
                ? `確かめています。写真・動画は${check.files.total}件中${check.files.total - check.files.left}件が終わりました。この画面を閉じても続きます。`
                : '確かめています。この画面を閉じても続きます。'}
            </p>
            {check.waiting && (
              <p>
                Googleドライブとうまくつながりません。しばらくすると、自動で続きを始めます。
              </p>
            )}
            <button type="button" disabled={busy} onClick={onStop} className={button}>
              止める
            </button>
          </>
        ) : (
          <>
            <div className="flex flex-wrap gap-gutter-sm">
              <button
                type="button"
                disabled={busy}
                onClick={() => onStart(false)}
                className={button}
              >
                すぐに確かめる
              </button>
              <button type="button" disabled={busy} onClick={() => onStart(true)} className={button}>
                すべて確かめる
              </button>
            </div>
            <p>
              「すぐに」は鍵とバックアップ、写真・動画10件ほどです。「すべて」は全部の写真・動画を開くので、100GBで4時間ほどかかります。だれかがアルバムを使っているあいだは、ゆっくり進みます。
            </p>
          </>
        )}
      </div>

      {check && (
        <div className="px-gutter-lg py-gutter-md flex flex-col gap-gutter-md font-body text-body-sm text-light-on-surface-variant text-pretty">
          {check.finished_at && (
            <p className="tabular-nums">
              {timeOf.format(new Date(check.finished_at * 1000))}に確かめた結果です。
            </p>
          )}
          <dl className="flex flex-col gap-gutter-md">
            {findings(check).map(({ question, answer, details }) => (
              <div key={question} className="flex flex-col gap-gutter-xs">
                <div className="flex items-baseline justify-between gap-gutter-md">
                  <dt className="font-title text-title-sm text-light-on-surface">{question}</dt>
                  <dd
                    className={`shrink-0 font-label text-label-md ${
                      answer === 'no'
                        ? 'text-light-error'
                        : answer === 'yes'
                          ? 'text-light-primary'
                          : ''
                    }`}
                  >
                    {ANSWERS[answer]}
                  </dd>
                </div>
                {details.map((detail) => (
                  <dd key={detail}>{detail}</dd>
                ))}
              </div>
            ))}
          </dl>
          {check.files.bad > 0 && (
            <div className="flex flex-col gap-gutter-xs">
              <ul className="list-disc pl-gutter-lg flex flex-col gap-gutter-xs">
                {check.files.bad_files.map((file) => (
                  <li key={file.moment_id}>
                    {dayOf.format(new Date(file.captured_at * 1000))}の
                    {file.media_type === 'video' ? '動画' : '写真'}：{BAD_FILE[file.found]}
                  </li>
                ))}
              </ul>
              {check.files.bad > check.files.bad_files.length && (
                <p>ほかに{check.files.bad - check.files.bad_files.length}件あります。</p>
              )}
              <p>
                ファイルには何もしていません。スマートフォンなどに元の写真・動画が残っていたら、消さないでください。
              </p>
            </div>
          )}
          <a
            href={GUIDE_URL}
            target="_blank"
            rel="noreferrer"
            className="self-start underline font-label text-label-md"
          >
            鍵の控えをパソコンで確かめる方法（英語）
          </a>
        </div>
      )}

      {error && (
        <p
          role="alert"
          className="px-gutter-lg py-gutter-md font-body text-body-sm text-light-error text-pretty"
        >
          {error}
        </p>
      )}
    </section>
  );
}
