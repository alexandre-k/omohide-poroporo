import { useState } from 'react';
import { api } from '../api/client';
import { SavedAlbumLogin } from '../notify/SavedAlbumLogin';
import { browserFacts, isSavedOnApple } from '../notify/place';
import type { JoinOption, MemberId } from '../types';
import { FamilyPrints } from './FamilyPrints';
import { Icon } from './Icon';
import { NameFields } from './NameFields';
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
  // The server lists the family only for the right invite code.
  const [joinOptions, setJoinOptions] = useState<JoinOption[] | null>(null);
  /** Nobody uses this album yet: this person starts it. */
  const [isNew, setIsNew] = useState(false);
  const [names, setNames] = useState({ shortName: '', fullName: '', reading: '' });
  const [selectedAccountId, setSelectedAccountId] = useState<MemberId | null>(null);
  const [inviteCode, setInviteCode] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [savedOnApple] = useState(() => isSavedOnApple(browserFacts()));
  const [errorMsg, setErrorMsg] = useState<string | null>(authError ?? null);

  const handleLineLogin = () => {
    window.location.href = api.lineLoginUrl();
  };

  const submit = async (action: () => Promise<void>) => {
    setSubmitting(true);
    setErrorMsg(null);
    try {
      await action();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '参加に失敗しました。');
    } finally {
      setSubmitting(false);
    }
  };

  const handleJoin = () => {
    const code = inviteCode.trim();
    if (!code) {
      setErrorMsg('招待コードを入力してください。');
      return;
    }
    if (!joinOptions) {
      void submit(async () => {
        const options = await api.getJoinOptions(code);
        setIsNew(options.is_new);
        setJoinOptions(options.members);
      });
    } else if (isNew) {
      void submit(async () => {
        await api.foundAlbum(code, names.shortName, names.fullName, names.reading);
        onJoinSuccess();
      });
    } else if (selectedAccountId) {
      void submit(async () => {
        await api.joinFamily(code, selectedAccountId);
        onJoinSuccess();
      });
    }
  };

  return (
    <div className="min-h-screen w-full bg-light-surface text-light-on-surface flex flex-col">
      <div className="flex-1 w-full max-w-md lg:max-w-6xl mx-auto flex flex-col px-page-margin lg:px-gutter-xl py-gutter-xl relative">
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

          <span className="max-[359px]:hidden inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-surface-container-low border border-light-outline-variant text-light-on-surface-variant whitespace-nowrap">
            <Icon name="lock" size={15} className="text-light-primary" />
            <span className="font-label text-label-sm">家族専用</span>
          </span>
        </header>

        {/* Main Auth Content */}
        <main className="my-auto py-gutter-lg grid grid-cols-1 lg:grid-cols-12 gap-gutter-xl lg:gap-section items-stretch">
          {/* Drawn photo prints. On a phone their height is capped, so the button below stays in view. */}
          <section
            aria-label="アルバムの紹介"
            className="lg:col-span-7 flex flex-col justify-center gap-gutter-md lg:gap-gutter-lg"
          >
            <FamilyPrints
              arrangement="album"
              className={`mx-auto w-full lg:max-w-none ${
                needsOnboarding || savedOnApple ? 'max-w-[32svh]' : 'max-w-[55svh]'
              }`}
            />

            <div className="flex flex-col gap-gutter-xs text-center lg:text-left px-gutter-sm lg:px-0">
              <h1 className="font-headline text-headline-lg-mobile lg:text-display-lg text-light-on-surface text-balance">
                {/* Each half stays whole, so a line never ends inside a word. */}
                <span className="inline-block">家族の思い出を、</span>
                <span className="inline-block">ひとつのアルバムに。</span>
              </h1>
              <p className="font-body text-body-md lg:text-body-lg text-light-on-surface-variant text-pretty max-w-xl mx-auto lg:mx-0">
                写真や動画を、家族だけで楽しめます。
              </p>
            </div>
          </section>

          {/* LINE Login or Onboarding Card */}
          <section
            aria-label="ログイン方法"
            className="lg:col-span-5 self-center w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-lg shadow-sm flex flex-col gap-gutter-md"
          >
            {!needsOnboarding && savedOnApple ? (
              <SavedAlbumLogin onSignedIn={onJoinSuccess} />
            ) : !needsOnboarding ? (
              <>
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
                  className="w-full inline-flex items-center justify-center gap-gutter-sm h-14 px-gutter-lg rounded-full bg-[#06C755] text-white font-label text-[17px] font-bold shadow-sm hover:opacity-95 transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
                >
                  <Icon name="chat_bubble" size={22} filled />
                  <span>LINEでログイン</span>
                </button>

                <p className="font-body text-body-sm text-light-on-surface-variant text-center">
                  <span className="block">パスワードはいりません。</span>
                  <span className="block">はじめての方は、家族の招待コードを使います。</span>
                </p>
              </>
            ) : (
              <>
                <div className="flex flex-col gap-gutter-xs">
                  <span className="font-label text-label-md text-light-primary">
                    はじめての方
                  </span>
                  <h2 className="font-headline text-headline-md text-light-on-surface">
                    {lineDisplayName ? `${lineDisplayName}さん、` : ''}ようこそ
                  </h2>
                  <p className="font-body text-body-md text-light-on-surface-variant">
                    {isNew
                      ? 'このアルバムは、まだだれも使っていません。あなたが最初のオーナーになります。家族は、あとから追加できます。'
                      : joinOptions
                      ? 'お名前を選んでください。'
                      : '家族の招待コードを入力してください。'}
                  </p>
                </div>

                {!joinOptions ? (
                  <div className="flex flex-col gap-gutter-xs">
                    <label
                      htmlFor="family-code-input"
                      className="font-label text-label-md text-light-on-surface"
                    >
                      家族の招待コード
                    </label>
                    <input
                      id="family-code-input"
                      type="text"
                      autoComplete="off"
                      value={inviteCode}
                      onChange={(e) => setInviteCode(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' && !e.nativeEvent.isComposing) handleJoin();
                      }}
                      placeholder="招待コードを入力"
                      className="w-full rounded-md border border-light-outline-variant bg-light-surface-container-lowest h-12 px-gutter-md font-body text-body-lg text-light-on-surface focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary"
                    />
                  </div>
                ) : isNew ? (
                  <NameFields value={names} onChange={setNames} />
                ) : (
                  <div role="group" aria-label="あなたのお名前" className="flex flex-col gap-gutter-sm">
                    {joinOptions.map((option) => {
                      const active = selectedAccountId === option.id;
                      return (
                        <button
                          key={option.id}
                          type="button"
                          aria-pressed={active}
                          disabled={option.taken}
                          onClick={() => setSelectedAccountId(option.id)}
                          className={`flex items-center justify-between gap-gutter-sm px-gutter-md py-gutter-sm rounded-md border text-left transition-colors disabled:opacity-50 ${
                            active
                              ? 'border-light-primary bg-light-surface-container-low'
                              : 'border-light-outline-variant bg-light-surface-container-lowest enabled:hover:bg-light-surface-container-low'
                          }`}
                        >
                          <div className="flex items-center gap-gutter-sm min-w-0">
                            <SafeImage
                              src=""
                              alt=""
                              fallbackLabel={option.short_name.slice(0, 1)}
                              className="w-10 h-10 rounded-full object-cover shrink-0"
                            />
                            <div className="min-w-0">
                              <p className="font-title text-title-md text-light-on-surface truncate">
                                {option.short_name}
                              </p>
                              {option.full_name !== option.short_name && (
                                <p className="font-body text-body-sm text-light-on-surface-variant truncate">
                                  {option.full_name}
                                </p>
                              )}
                            </div>
                          </div>
                          {option.taken ? (
                            <span className="font-label text-label-sm text-light-on-surface-variant whitespace-nowrap">
                              参加済み
                            </span>
                          ) : (
                            <Icon
                              name={active ? 'check_circle' : 'radio_button_unchecked'}
                              size={26}
                              filled={active}
                              className={active ? 'text-light-primary' : 'text-light-outline'}
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                )}

                {errorMsg && (
                  <p role="alert" className="font-body text-body-sm text-light-error">
                    {errorMsg}
                  </p>
                )}

                <button
                  type="button"
                  disabled={
                    submitting ||
                    (isNew
                      ? names.shortName.trim() === ''
                      : joinOptions !== null && !selectedAccountId)
                  }
                  onClick={handleJoin}
                  className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-50 transition-colors"
                >
                  <span>{submitting
                      ? '確認中...'
                      : isNew
                        ? 'アルバムをはじめる'
                        : joinOptions
                          ? 'アルバムに参加'
                          : '次へ'}</span>
                  <Icon name="arrow_forward" size={20} />
                </button>

                <button
                  type="button"
                  onClick={onLogout}
                  className="w-full h-11 text-center font-label text-label-md text-light-on-surface-variant hover:underline"
                >
                  別のLINEアカウントでやり直す
                </button>
              </>
            )}
          </section>
        </main>
      </div>
    </div>
  );
}
