import { useCallback, useEffect, useRef, useState } from 'react';
import type { MomentItem } from '../types';
import {
  SAVE_LIMIT_BYTES,
  SHEET_LIMIT_BYTES,
  download,
  keep,
  needsShareSheet,
  readOriginal,
} from '../utils/saveOriginal';
import { Dialog } from './Dialog';

type Step =
  | { name: 'reading'; fraction: number }
  | { name: 'ready'; file: File }
  | { name: 'too-big' }
  | { name: 'failed' };

/** Gets the original ready. On an iPhone or iPad the share sheet then opens, which has 「画像を保存」 /
 * 「ビデオを保存」. Elsewhere the file goes straight to the downloads. */
export function SaveOriginalModal({
  moment,
  onClose,
}: {
  moment: MomentItem;
  onClose: () => void;
}) {
  const [step, setStep] = useState<Step>({ name: 'reading', fraction: 0 });
  const [attempt, setAttempt] = useState(0);
  const isVideo = moment.type === 'video';
  // The page behind may render again meanwhile, which must not start the reading over.
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const [opensSheet] = useState(needsShareSheet);
  const saveLabel = isVideo ? 'ビデオを保存' : '画像を保存';

  const openSheet = useCallback(async (file: File) => {
    try {
      await navigator.share({ files: [file] });
      closeRef.current();
    } catch {
      // Safari opens the sheet only shortly after a tap. When reading took longer, or the
      // person closed the sheet, the button is still there to open it.
    }
  }, []);

  useEffect(() => {
    const abort = new AbortController();
    setStep({ name: 'reading', fraction: 0 });
    const limit = opensSheet ? SHEET_LIMIT_BYTES : SAVE_LIMIT_BYTES;
    readOriginal(moment, limit, abort.signal, (fraction) => setStep({ name: 'reading', fraction }))
      .then((file) => {
        if (abort.signal.aborted) return;
        if (!opensSheet) {
          if (file) keep(file);
          else download(moment);
          closeRef.current();
        } else if (file) {
          setStep({ name: 'ready', file });
          void openSheet(file);
        } else {
          setStep({ name: 'too-big' });
        }
      })
      .catch(() => {
        if (!abort.signal.aborted) setStep({ name: 'failed' });
      });
    return () => abort.abort();
  }, [moment, attempt, openSheet, opensSheet]);

  const percent = step.name === 'reading' ? Math.round(step.fraction * 100) : 0;
  const text = {
    reading: '元の画質のまま準備しています。',
    ready: `次の画面で「${saveLabel}」を選ぶと、写真アプリに入ります。`,
    'too-big':
      '大きい動画なので、写真アプリではなく「ファイル」アプリのダウンロードに保存されます。',
    failed: '準備できませんでした。通信状況を確認して、もう一度お試しください。',
  }[step.name];

  const primary =
    step.name === 'ready'
      ? { label: '保存する', run: () => void openSheet(step.file) }
      : step.name === 'too-big'
        ? {
            label: 'ダウンロード',
            run: () => {
              download(moment);
              onClose();
            },
          }
        : step.name === 'failed'
          ? { label: 'もう一度', run: () => setAttempt((n) => n + 1) }
          : null;

  return (
    <Dialog titleId="save-original-title" onClose={onClose}>
      <h2
        id="save-original-title"
        className="font-headline text-headline-sm text-light-on-surface"
      >
        {isVideo ? '動画を保存' : '写真を保存'}
      </h2>
      <p role="status" className="font-body text-body-md text-light-on-surface-variant text-pretty">
        {text}
      </p>
      {step.name === 'reading' && (
        <div
          role="progressbar"
          aria-label="準備の進み具合"
          aria-valuenow={percent}
          className="w-full h-2 rounded-full bg-light-surface-container overflow-hidden"
        >
          <div className="h-full bg-light-primary" style={{ width: `${percent}%` }} />
        </div>
      )}
      <div className="flex gap-gutter-sm">
        <button
          type="button"
          onClick={onClose}
          className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          {step.name === 'ready' ? '閉じる' : 'キャンセル'}
        </button>
        {primary && (
          <button
            type="button"
            onClick={primary.run}
            className="flex-1 px-gutter-lg py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            {primary.label}
          </button>
        )}
      </div>
    </Dialog>
  );
}
