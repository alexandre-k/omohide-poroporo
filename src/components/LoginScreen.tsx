import { useState } from 'react';
import {
  FAMILY_CODE,
  FAMILY_MEMBERS,
  FAMILY_NAME,
  IMAGES,
} from '../data/keepsakeData';
import type { FamilyMember, MemberId, OAuthProvider } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface LoginScreenProps {
  onLogin: (memberId: Exclude<MemberId, 'milo'>) => void;
}

export function LoginScreen({ onLogin }: LoginScreenProps) {
  const loginAccounts: FamilyMember[] = FAMILY_MEMBERS.filter((m) => m.canLogin);
  const [modalProvider, setModalProvider] = useState<OAuthProvider | null>(null);
  const [selectedAccountId, setSelectedAccountId] = useState<Exclude<MemberId, 'milo'>>('maya');
  const [inviteOpen, setInviteOpen] = useState(false);
  const [inviteCode, setInviteCode] = useState(FAMILY_CODE);
  const [inviteMessage, setInviteMessage] = useState<{
    ok: boolean;
    text: string;
  } | null>(null);

  const handleApplyInvite = () => {
    const trimmed = inviteCode.trim().toUpperCase();
    if (trimmed === FAMILY_CODE) {
      setInviteMessage({
        ok: true,
        text: `「${FAMILY_NAME}」の共有アルバムが見つかりました。上のOAuthボタンからログインしてください。`,
      });
    } else {
      setInviteMessage({
        ok: false,
        text: `招待コードが見つかりませんでした。例：${FAMILY_CODE}`,
      });
    }
  };

  return (
    <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex flex-col">
      <div className="flex-1 w-full max-w-md lg:max-w-5xl mx-auto flex flex-col justify-between px-page-margin lg:px-gutter-xl py-gutter-xl relative">
        {/* Top Brand Header */}
        <header className="flex items-center justify-between gap-gutter-sm pt-gutter-sm">
          <div className="flex items-center gap-gutter-sm">
            <div className="w-9 h-9 rounded-full bg-light-primary text-light-on-primary flex items-center justify-center shadow-sm">
              <Icon name="auto_stories" size={20} filled />
            </div>
            <span className="font-headline text-headline-md text-light-on-surface whitespace-nowrap">
              おもひでぽろぽろ
            </span>
          </div>

          <span className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-on-surface-variant whitespace-nowrap">
            <Icon name="lock" size={15} className="text-light-primary" />
            <span className="font-label text-label-sm">家族専用</span>
          </span>
        </header>

        {/* Main Auth Content */}
        <main className="my-gutter-lg lg:my-auto grid grid-cols-1 lg:grid-cols-12 gap-gutter-xl lg:gap-section items-stretch">
          {/* Editorial Family Photo Print Preview */}
          <section
            aria-label="家族フォトブックのイメージ"
            className="lg:col-span-7 flex flex-col justify-center gap-gutter-md lg:gap-gutter-lg"
          >
            <div className="bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-sm shadow-sm">
              <div className="relative rounded-md overflow-hidden aspect-[16/10] bg-light-surface-container-low">
                <SafeImage
                  src={IMAGES.momentFamilyPorch}
                  alt="チェン家の団らんの思い出"
                  className="w-full h-full object-cover"
                />
                <div className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-light-inverse-surface/80 via-light-inverse-surface/35 to-transparent p-gutter-md flex items-end justify-between gap-gutter-sm">
                  <div className="flex -space-x-2">
                    {FAMILY_MEMBERS.map((member) => (
                      <SafeImage
                        key={member.id}
                        src={member.avatar}
                        alt={member.fullName}
                        fallbackLabel={member.shortName.slice(0, 1)}
                        className="w-8 h-8 rounded-full object-cover ring-2 ring-light-surface-container-lowest"
                      />
                    ))}
                  </div>
                  <span className="font-label text-label-sm text-light-inverse-on-surface bg-light-inverse-surface/75 px-gutter-sm py-gutter-xs rounded-full whitespace-nowrap">
                    {FAMILY_NAME}のアルバム
                  </span>
                </div>
              </div>
            </div>

            <div className="flex flex-col gap-gutter-xs text-center lg:text-left px-gutter-sm lg:px-0">
              <h1 className="font-headline text-headline-lg-mobile lg:text-display-lg text-light-on-surface text-balance">
                家族の思い出を、ひとつのアルバムに。
              </h1>
              <p className="font-body text-body-md lg:text-body-lg text-light-on-surface-variant text-pretty max-w-xl mx-auto lg:mx-0">
                成長のタイムラインや家族ごとのアルバムを、いつものアカウントで安全に共有できます。
              </p>
            </div>
          </section>

          {/* OAuth Login Card */}
          <section
            aria-label="ログイン方法"
            className="lg:col-span-5 self-center w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-sm flex flex-col gap-gutter-md"
          >
            <div className="flex flex-col gap-gutter-xs">
              <h2 className="font-title text-title-md text-light-on-surface">
                外部アカウントでログイン
              </h2>
              <p className="font-body text-body-sm text-light-on-surface-variant">
                パスワードの登録は不要です。認証プロバイダーを選択してください。
              </p>
            </div>

            <div className="flex flex-col gap-gutter-sm">
              {/* Google */}
              <button
                type="button"
                onClick={() => setModalProvider('Google')}
                className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-lowest border border-light-outline text-light-on-surface font-label text-label-lg shadow-sm hover:bg-light-surface-container-low hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <svg className="w-5 h-5 shrink-0" viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    fill="#4285F4"
                    d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z"
                  />
                  <path
                    fill="#34A853"
                    d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z"
                  />
                  <path
                    fill="#FBBC05"
                    d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z"
                  />
                  <path
                    fill="#EA4335"
                    d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z"
                  />
                </svg>
                <span>Googleでログイン</span>
              </button>

              {/* Apple */}
              <button
                type="button"
                onClick={() => setModalProvider('Apple')}
                className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-md rounded-full bg-light-inverse-surface text-light-inverse-on-surface font-label text-label-lg hover:opacity-90 transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <svg className="w-5 h-5 shrink-0 fill-current" viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M17.05 20.28c-.98.95-2.05.8-3.08.35-1.09-.46-2.09-.48-3.24 0-1.44.62-2.2.44-3.06-.35C2.79 15.25 3.51 7.59 9.05 7.31c1.35.07 2.29.74 3.08.8 1.18-.24 2.31-.93 3.57-.84 1.51.12 2.65.72 3.4 1.8-3.12 1.87-2.38 5.98.48 7.13-.57 1.5-1.31 2.99-2.54 4.09zM12.03 7.25c-.15-2.23 1.66-4.07 3.74-4.25.29 2.58-2.34 4.5-3.74 4.25z" />
                </svg>
                <span>Appleでログイン</span>
              </button>

              {/* LINE */}
              <button
                type="button"
                onClick={() => setModalProvider('LINE')}
                className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-md rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-on-surface font-label text-label-lg hover:bg-light-surface-container hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
              >
                <Icon name="chat_bubble" size={20} filled className="text-light-tertiary" />
                <span>LINEでログイン</span>
              </button>
            </div>

            <div className="flex items-center gap-gutter-sm pt-gutter-xs">
              <div className="flex-1 h-px bg-light-outline-variant" />
              <span className="font-label text-label-sm text-light-on-surface-variant">
                または
              </span>
              <div className="flex-1 h-px bg-light-outline-variant" />
            </div>

            <button
              type="button"
              aria-expanded={inviteOpen}
              onClick={() => setInviteOpen((prev) => !prev)}
              className="w-full inline-flex items-center justify-center gap-gutter-xs py-gutter-xs text-light-primary font-label text-label-md hover:underline"
            >
              <Icon name="qr_code_2" size={18} />
              <span>家族の招待コードで参加する</span>
            </button>

            {inviteOpen && (
              <div className="bg-light-surface-container-low border border-light-outline-variant rounded-md p-gutter-md flex flex-col gap-gutter-sm animate-surface-enter">
                <label
                  htmlFor="family-code-input"
                  className="font-label text-label-sm text-light-on-surface"
                >
                  家族コード（例：{FAMILY_CODE}）
                </label>
                <div className="flex items-center gap-gutter-sm">
                  <input
                    id="family-code-input"
                    type="text"
                    value={inviteCode}
                    onChange={(e) => setInviteCode(e.target.value)}
                    className="flex-1 min-w-0 rounded-md border border-light-outline-variant bg-light-surface-container-lowest px-gutter-md py-gutter-xs font-mono text-mono-sm text-light-on-surface focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary"
                  />
                  <button
                    type="button"
                    onClick={handleApplyInvite}
                    className="shrink-0 px-gutter-md py-gutter-xs rounded-full bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors whitespace-nowrap"
                  >
                    確認
                  </button>
                </div>
                {inviteMessage && (
                  <p
                    role="status"
                    className={`font-body text-body-sm ${
                      inviteMessage.ok ? 'text-light-tertiary' : 'text-light-error'
                    }`}
                  >
                    {inviteMessage.text}
                  </p>
                )}
              </div>
            )}
          </section>
        </main>

        {/* Footer Privacy Note */}
        <footer className="text-center pb-gutter-sm">
          <p className="font-body text-body-sm text-light-on-surface-variant">
            招待された家族のみが写真・動画を閲覧できます
          </p>
        </footer>
      </div>

      {/* OAuth Account Picker Modal */}
      {modalProvider && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="oauth-modal-title"
          className="fixed inset-0 z-50 bg-light-on-surface/40 backdrop-blur-[2px] flex items-end sm:items-center justify-center p-gutter-md"
          onClick={() => setModalProvider(null)}
        >
          <div
            className="w-full max-w-md bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-xl flex flex-col gap-gutter-md animate-sheet-up"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-gutter-sm">
              <div className="flex flex-col gap-gutter-xs">
                <span className="font-label text-label-sm text-light-primary">
                  {modalProvider} アカウント認証
                </span>
                <h2
                  id="oauth-modal-title"
                  className="font-headline text-headline-sm text-light-on-surface"
                >
                  アカウントを選択
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setModalProvider(null)}
                aria-label="認証画面を閉じる"
                className="inline-flex items-center justify-center w-9 h-9 rounded-full bg-light-surface-container-low text-light-on-surface-variant hover:text-light-on-surface transition-colors"
              >
                <Icon name="close" size={18} />
              </button>
            </div>

            <p className="font-body text-body-sm text-light-on-surface-variant">
              ログインすると、共有ファミリーアカウント「{FAMILY_NAME}」にアクセスします。
            </p>

            <div className="flex flex-col gap-gutter-xs">
              {loginAccounts.map((account) => {
                const active = selectedAccountId === account.id;
                return (
                  <button
                    key={account.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setSelectedAccountId(account.id as Exclude<MemberId, 'milo'>)}
                    className={`flex items-center justify-between gap-gutter-sm p-gutter-sm rounded-md border text-left transition-colors ${
                      active
                        ? 'border-light-primary bg-light-surface-container-low'
                        : 'border-light-outline-variant bg-light-surface-container-lowest hover:bg-light-surface-container-low'
                    }`}
                  >
                    <div className="flex items-center gap-gutter-sm min-w-0">
                      <SafeImage
                        src={account.avatar}
                        alt={account.fullName}
                        fallbackLabel={account.shortName.slice(0, 1)}
                        className="w-10 h-10 rounded-full object-cover shrink-0"
                      />
                      <div className="min-w-0">
                        <p className="font-title text-title-sm text-light-on-surface truncate">
                          {account.fullName}
                        </p>
                        <p className="font-mono text-mono-sm text-light-on-surface-variant truncate">
                          {account.email}
                        </p>
                      </div>
                    </div>
                    <Icon
                      name={active ? 'check_circle' : 'radio_button_unchecked'}
                      size={20}
                      filled={active}
                      className={active ? 'text-light-primary' : 'text-light-outline-variant'}
                    />
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              onClick={() => {
                setModalProvider(null);
                onLogin(selectedAccountId);
              }}
              className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
            >
              <span>このアカウントで続ける</span>
              <Icon name="arrow_forward" size={20} />
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
