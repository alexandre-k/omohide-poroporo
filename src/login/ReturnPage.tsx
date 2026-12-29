import { api } from '../api/client';
import { Icon } from '../components/Icon';
import type { WayBack } from './wayBack';

/** Where a login lands when LINE opened another browser than the one it started in. */
export function ReturnPage({ wayBack: { browser, url } }: { wayBack: WayBack }) {
  return (
    <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex flex-col">
      <header className="flex items-center gap-gutter-sm px-page-margin py-gutter-md border-b border-light-outline-variant">
        <div className="w-8 h-8 rounded-full bg-light-primary text-light-on-primary flex items-center justify-center">
          <Icon name="auto_stories" size={18} filled />
        </div>
        <span className="font-headline text-headline-sm">おもひでぽろぽろ</span>
      </header>

      <main className="m-auto w-full px-page-margin py-section max-w-sm text-center">
        <h1 className="font-headline text-headline-md text-balance">
          <span className="inline-block">あと少しで</span>
          <span className="inline-block">ログインできます</span>
        </h1>
        <p className="mt-gutter-sm font-body text-[17px] leading-7 text-pretty">
          下のボタンを押して、{browser}に戻ってください。
        </p>
        <a
          href={url}
          className="mt-gutter-lg w-full inline-flex items-center justify-center h-14 px-gutter-lg rounded-full bg-light-primary text-light-on-primary font-label text-[19px] font-bold shadow-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
        >
          {browser}に戻る
        </a>
        <p className="mt-gutter-xl font-body text-[15px] leading-6 text-light-on-surface-variant">
          {browser}が開かないときは
          <a
            href={api.lineLoginUrl()}
            className="min-h-11 flex items-center justify-center font-label text-[17px] text-light-primary underline underline-offset-4"
          >
            このままここでログインする
          </a>
        </p>
      </main>
    </div>
  );
}
