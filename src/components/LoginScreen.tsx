import { useState } from 'react';
import { api } from '../api/client';
import { FAMILY_MEMBERS, FAMILY_NAME, IMAGES } from '../data/keepsakeData';
import type { FamilyMember, MemberId } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface LoginScreenProps {
  needsOnboarding?: boolean;
  lineDisplayName?: string;
  authError?: string | null;
  onJoinSuccess: () => void;
  onLogout: () => void;
}

export function LoginScreen({
  needsOnboarding = false,
  lineDisplayName,
  authError,
  onJoinSuccess,
  onLogout,
}: LoginScreenProps) {
  const loginAccounts: FamilyMember[] = FAMILY_MEMBERS.filter((m) => m.canLogin);
  const [selectedAccountId, setSelectedAccountId] = useState<Exclude<MemberId, 'milo'>>('maya');
  const [inviteCode, setInviteCode] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(authError ?? null);

  const handleLineLogin = () => {
    window.location.href = api.lineLoginUrl();
  };

  const handleJoin = async () => {
    if (!inviteCode.trim()) {
      setErrorMsg('招待コードを入力してください。');
      return;
    }
    setSubmitting(true);
    setErrorMsg(null);
    try {
      await api.joinFamily(inviteCode.trim(), selectedAccountId);
      onJoinSuccess();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '参加に失敗しました。');
    } finally {
      setSubmitting(false);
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
                  alt="家族の団らんの思い出"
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
                LINEアカウントでログインして、写真や動画を家族と安全に共有できます。
              </p>
            </div>
          </section>

          {/* LINE Login or Onboarding Card */}
          <section
            aria-label="ログイン方法"
            className="lg:col-span-5 self-center w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-sm flex flex-col gap-gutter-md"
          >
            {!needsOnboarding ? (
              <>
                <div className="flex flex-col gap-gutter-xs">
                  <h2 className="font-title text-title-md text-light-on-surface">
                    LINEでログイン
                  </h2>
                  <p className="font-body text-body-sm text-light-on-surface-variant">
                    招待された家族のみがアクセスできます。パスワードは不要です。
                  </p>
                </div>

                {errorMsg && (
                  <p
                    role="alert"
                    className="font-body text-body-sm text-light-error bg-light-surface-container-low border border-light-error/30 rounded-md px-gutter-md py-gutter-sm"
                  >
                    {errorMsg}
                  </p>
                )}

                <button
                  type="button"
                  onClick={handleLineLogin}
                  className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-md rounded-full bg-[#06C755] text-white font-label text-label-lg shadow-sm hover:opacity-95 transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
                >
                  <Icon name="chat_bubble" size={20} filled />
                  <span>LINEでログイン</span>
                </button>

                <p className="font-body text-body-sm text-light-on-surface-variant text-center">
                  初回ログイン時に家族の招待コードで本人確認を行います。
                </p>
              </>
            ) : (
              <>
                <div className="flex flex-col gap-gutter-xs">
                  <span className="font-label text-label-sm text-light-primary">
                    初回セットアップ
                  </span>
                  <h2 className="font-title text-title-md text-light-on-surface">
                    {lineDisplayName ? `${lineDisplayName}さん、` : ''}ようこそ
                  </h2>
                  <p className="font-body text-body-sm text-light-on-surface-variant">
                    家族の招待コードを入力し、ご自身のメンバーを選択してください。
                  </p>
                </div>

                <div className="flex flex-col gap-gutter-xs">
                  <label
                    htmlFor="family-code-input"
                    className="font-label text-label-sm text-light-on-surface"
                  >
                    家族の招待コード
                  </label>
                  <input
                    id="family-code-input"
                    type="text"
                    value={inviteCode}
                    onChange={(e) => setInviteCode(e.target.value)}
                    placeholder="招待コードを入力"
                    className="w-full rounded-md border border-light-outline-variant bg-light-surface-container-lowest px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary"
                  />
                </div>

                <div className="flex flex-col gap-gutter-xs">
                  <span className="font-label text-label-sm text-light-on-surface">
                    あなたのメンバー
                  </span>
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
                            className="w-9 h-9 rounded-full object-cover shrink-0"
                          />
                          <div className="min-w-0">
                            <p className="font-title text-title-sm text-light-on-surface truncate">
                              {account.fullName}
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

                {errorMsg && (
                  <p role="alert" className="font-body text-body-sm text-light-error">
                    {errorMsg}
                  </p>
                )}

                <button
                  type="button"
                  disabled={submitting}
                  onClick={handleJoin}
                  className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-50 transition-colors"
                >
                  <span>{submitting ? '確認中...' : 'アルバムに参加'}</span>
                  <Icon name="arrow_forward" size={20} />
                </button>

                <button
                  type="button"
                  onClick={onLogout}
                  className="w-full text-center font-label text-label-md text-light-on-surface-variant hover:underline"
                >
                  別のLINEアカウントでやり直す
                </button>
              </>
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
    </div>
  );
}
