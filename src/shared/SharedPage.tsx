import { useCallback, useEffect, useState } from 'react';
import { api, ApiError } from '../api/client';
import { Icon } from '../components/Icon';
import { SharedPicture } from './SharedPicture';
import { SharedViewer } from './SharedViewer';
import { countLabel, lastDayLabel, type SharedMoments } from './sharedLink';

export type SharedState =
  | { step: 'loading' }
  | { step: 'open'; shared: SharedMoments }
  /** The link is unknown or has ended, and `message` says which. */
  | { step: 'closed'; message: string }
  | { step: 'failed' };

/** What someone outside the family sees of a share link: no login, no names, nothing else. */
export function SharedPage({ token }: { token: string }) {
  const [state, setState] = useState<SharedState>({ step: 'loading' });

  const load = useCallback(async () => {
    setState({ step: 'loading' });
    try {
      setState({ step: 'open', shared: await api.getShared(token) });
    } catch (err) {
      const closed = err instanceof ApiError && (err.status === 403 || err.status === 404);
      setState(closed ? { step: 'closed', message: err.message } : { step: 'failed' });
    }
  }, [token]);

  useEffect(() => {
    document.title = '共有された写真 — おもひでぽろぽろ';
    void load();
  }, [load]);

  return <SharedView state={state} onRetry={() => void load()} />;
}

export function SharedView({ state, onRetry }: { state: SharedState; onRetry: () => void }) {
  return (
    <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex flex-col">
      <header className="flex items-center gap-gutter-sm px-page-margin py-gutter-md border-b border-light-outline-variant">
        <div className="w-8 h-8 rounded-full bg-light-primary text-light-on-primary flex items-center justify-center">
          <Icon name="auto_stories" size={18} filled />
        </div>
        <span className="font-headline text-headline-sm">おもひでぽろぽろ</span>
      </header>

      {state.step === 'loading' && (
        <p role="status" className="m-auto font-body text-body-md text-light-on-surface-variant">
          読み込み中...
        </p>
      )}
      {state.step === 'closed' && (
        <Notice icon="link_off" title={state.message}>
          写真を見たいときは、リンクを送ってくれた人に聞いてください。
        </Notice>
      )}
      {state.step === 'failed' && (
        <Notice icon="cloud_off" title="写真を読み込めませんでした。">
          通信状況を確認して、もう一度お試しください。
          <button
            type="button"
            onClick={onRetry}
            className="block mx-auto mt-gutter-lg px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            もう一度読み込む
          </button>
        </Notice>
      )}
      {state.step === 'open' && state.shared.moments.length === 0 && (
        <Notice icon="photo_library" title="ここにはもう写真がありません。">
          写真を見たいときは、リンクを送ってくれた人に聞いてください。
        </Notice>
      )}
      {state.step === 'open' && state.shared.moments.length > 0 && (
        <SharedGallery shared={state.shared} />
      )}
    </div>
  );
}

function Notice({ icon, title, children }: { icon: string; title: string; children: React.ReactNode }) {
  return (
    <main className="m-auto px-page-margin py-section max-w-sm text-center">
      <Icon name={icon} size={40} className="text-light-primary" />
      <h1 className="mt-gutter-md font-headline text-headline-md text-balance">{title}</h1>
      <div className="mt-gutter-sm font-body text-body-md text-light-on-surface-variant text-pretty">
        {children}
      </div>
    </main>
  );
}

function SharedGallery({ shared }: { shared: SharedMoments }) {
  const { moments } = shared;
  const [open, setOpen] = useState<number | null>(null);

  // On a phone people leave a photo with the back button, so that must not leave the page.
  useEffect(() => {
    const handleBack = () => setOpen(null);
    window.addEventListener('popstate', handleBack);
    return () => window.removeEventListener('popstate', handleBack);
  }, []);
  const handleOpen = (index: number) => {
    window.history.pushState(null, '');
    setOpen(index);
  };

  return (
    <main className="flex-1 w-full max-w-4xl mx-auto px-page-margin py-gutter-xl flex flex-col gap-gutter-lg">
      <div>
        <h1 className="font-headline text-headline-lg-mobile">{countLabel(moments)}</h1>
        <p className="mt-gutter-xs font-body text-body-md text-light-on-surface-variant">
          {lastDayLabel(shared.expires_at)}まで見られます。
        </p>
      </div>

      <ul
        className={
          moments.length === 1 ? 'max-w-xl' : 'grid grid-cols-2 sm:grid-cols-3 gap-gutter-sm'
        }
      >
        {moments.map((moment, index) => (
          <li key={moment.media_url}>
            <button
              type="button"
              onClick={() => handleOpen(index)}
              aria-label={`${index + 1}枚目の${moment.type === 'video' ? '動画' : '写真'}を大きく見る`}
              className="relative block w-full rounded-md overflow-hidden bg-light-surface-container focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
            >
              <SharedPicture
                src={moment.image_url}
                alt=""
                className={moments.length === 1 ? 'w-full min-h-48' : 'w-full aspect-square object-cover'}
              />
              {moment.type === 'video' && (
                <span className="absolute inset-0 m-auto w-12 h-12 rounded-full bg-light-inverse-surface/75 text-light-inverse-on-surface flex items-center justify-center">
                  <Icon name="play_arrow" size={28} filled />
                </span>
              )}
            </button>
          </li>
        ))}
      </ul>

      <p className="mt-auto pt-gutter-lg font-body text-body-sm text-light-on-surface-variant text-center text-pretty">
        リンクを知っている人は誰でも見られます。ほかの人には送らないでください。
      </p>

      {open !== null && (
        <SharedViewer moments={moments} start={open} onClose={() => window.history.back()} />
      )}
    </main>
  );
}
