import { useRef, useState } from 'react';
import {
  FAMILY_MEMBERS,
  FAMILY_NAME,
  UPLOAD_PRESET_MEDIA,
} from '../data/keepsakeData';
import type { MediaType, MemberId } from '../types';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface MediaCandidate {
  id: string;
  src: string;
  alt: string;
  type: MediaType;
  duration?: string;
}

interface UploadMediaScreenProps {
  activeSubscriberCount: number;
  onPostMoment: (payload: {
    imageUrl: string;
    type: MediaType;
    duration?: string;
    people: MemberId[];
    caption: string;
    notifySubscribers: boolean;
  }) => void;
  onViewTimeline: () => void;
}

export function UploadMediaScreen({
  activeSubscriberCount,
  onPostMoment,
  onViewTimeline,
}: UploadMediaScreenProps) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [candidates, setCandidates] = useState<MediaCandidate[]>(UPLOAD_PRESET_MEDIA);
  const [selectedId, setSelectedId] = useState<string>(UPLOAD_PRESET_MEDIA[0].id);
  const [taggedPeople, setTaggedPeople] = useState<MemberId[]>(['milo']);
  const [caption, setCaption] = useState('ラグの上で朝の陽だまりを見つけたミロ。');
  const [notifySubscribers, setNotifySubscribers] = useState(true);
  const [showSuccessToast, setShowSuccessToast] = useState(false);

  const selectedMedia =
    candidates.find((c) => c.id === selectedId) ?? candidates[0];

  const togglePerson = (personId: MemberId) => {
    setTaggedPeople((prev) =>
      prev.includes(personId)
        ? prev.filter((id) => id !== personId)
        : [...prev, personId],
    );
  };

  const handleFilePick = (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files ?? []);
    if (files.length === 0) return;

    files.forEach((file, index) => {
      const isVideo = file.type.startsWith('video/');
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result !== 'string') return;
        const newId = `local-${Date.now()}-${index}`;
        const nextItem: MediaCandidate = {
          id: newId,
          src: reader.result,
          alt: file.name,
          type: isVideo ? 'video' : 'photo',
          duration: isVideo ? '0:15' : undefined,
        };
        setCandidates((prev) => [nextItem, ...prev].slice(0, 7));
        if (index === 0) {
          setSelectedId(newId);
        }
      };
      reader.readAsDataURL(file);
    });

    e.target.value = '';
  };

  const handleSubmit = () => {
    const people: MemberId[] = taggedPeople.length > 0 ? taggedPeople : ['milo'];
    onPostMoment({
      imageUrl: selectedMedia.src,
      type: selectedMedia.type,
      duration: selectedMedia.duration,
      people,
      caption: caption.trim() || '新しい思い出を追加しました。',
      notifySubscribers,
    });
    setShowSuccessToast(true);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  return (
    <div className="flex flex-col gap-gutter-xl animate-surface-enter">
      {/* Confirmation Toast */}
      {showSuccessToast && (
        <div
          role="status"
          aria-live="polite"
          className="w-full flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md rounded-lg bg-light-inverse-surface text-light-inverse-on-surface shadow-md"
        >
          <div className="flex items-center gap-gutter-sm min-w-0">
            <Icon
              name="notifications_active"
              size={20}
              filled
              className="text-light-inverse-primary"
            />
            <div className="flex flex-col min-w-0">
              <span className="font-label text-label-md text-light-inverse-on-surface">
                タイムラインに投稿しました
              </span>
              <span className="font-body text-body-sm text-light-inverse-on-surface/80">
                {notifySubscribers
                  ? `登録済みの家族${activeSubscriberCount}人に通知を送信しました`
                  : '通知を送信せずに追加しました'}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-sm shrink-0">
            <button
              type="button"
              onClick={onViewTimeline}
              className="font-label text-label-md text-light-inverse-primary hover:underline whitespace-nowrap"
            >
              見る
            </button>
            <button
              type="button"
              onClick={() => setShowSuccessToast(false)}
              aria-label="通知を閉じる"
              className="inline-flex items-center justify-center w-8 h-8 rounded-full hover:bg-light-inverse-on-surface/15 text-light-inverse-on-surface shrink-0 transition-colors"
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
      )}

      {/* Page Heading */}
      <section className="flex flex-col gap-gutter-xs" aria-labelledby="upload-heading">
        <h2
          id="upload-heading"
          className="font-headline text-headline-md text-light-on-surface"
        >
          思い出を追加
        </h2>
        <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
          {FAMILY_NAME}のタイムラインに共有する写真や動画を選びましょう。
        </p>
      </section>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-gutter-xl items-start">
        {/* Selected Media Preview & Thumbnail Strip */}
        <section
          className="lg:col-span-6 w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-md shadow-sm flex flex-col gap-gutter-md"
          aria-label="選択した写真と動画"
        >
          <div className="relative w-full aspect-[4/3] rounded bg-light-surface-container overflow-hidden">
            {selectedMedia.type === 'video' &&
            selectedMedia.src.startsWith('data:video/') ? (
              <video
                src={selectedMedia.src}
                controls
                className="w-full h-full object-cover"
              />
            ) : (
              <SafeImage
                src={selectedMedia.src}
                alt={selectedMedia.alt}
                className="w-full h-full object-cover"
              />
            )}
            {selectedMedia.type === 'video' && (
              <div className="absolute bottom-gutter-sm right-gutter-sm inline-flex items-center gap-gutter-xs px-gutter-sm py-gutter-xs rounded-full bg-light-inverse-surface text-light-inverse-on-surface">
                <Icon name="videocam" size={16} filled />
                <span className="font-mono text-mono-sm tabular-nums">
                  {selectedMedia.duration ?? '0:18'}
                </span>
              </div>
            )}
          </div>

          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,video/*"
            multiple
            className="hidden"
            onChange={handleFilePick}
          />

          <div className="grid grid-cols-4 gap-gutter-sm items-center">
            {candidates.slice(0, 3).map((item) => {
              const active = item.id === selectedMedia.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setSelectedId(item.id)}
                  className={`relative aspect-square rounded overflow-hidden transition-all ${
                    active
                      ? 'ring-2 ring-light-primary ring-offset-1 ring-offset-light-surface-container-lowest'
                      : 'border border-light-outline-variant hover:border-light-primary/60'
                  }`}
                >
                  <SafeImage
                    src={item.src}
                    alt={item.alt}
                    className="w-full h-full object-cover"
                  />
                  {item.type === 'video' && (
                    <span className="absolute bottom-gutter-xs right-gutter-xs bg-light-inverse-surface text-light-inverse-on-surface rounded-full p-0.5 flex items-center justify-center">
                      <Icon name="play_arrow" size={12} filled />
                    </span>
                  )}
                </button>
              );
            })}

            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              aria-label="写真や動画をさらに追加"
              className="aspect-square rounded border border-dashed border-light-outline bg-light-surface-container-low hover:bg-light-surface-container flex flex-col items-center justify-center gap-gutter-xs text-light-on-surface-variant transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
            >
              <Icon name="add_photo_alternate" size={20} className="text-light-primary" />
              <span className="font-label text-label-sm">追加</span>
            </button>
          </div>
        </section>

        {/* Form Controls Column */}
        <div className="lg:col-span-6 flex flex-col gap-gutter-xl">
          {/* Tag People */}
          <section className="flex flex-col gap-gutter-md" aria-labelledby="tag-people-heading">
            <div className="flex items-baseline justify-between gap-gutter-sm">
              <h3
                id="tag-people-heading"
                className="font-title text-title-md text-light-on-surface"
              >
                写っている家族
              </h3>
              <span className="font-body text-body-sm text-light-on-surface-variant">
                各アルバムに自動追加
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-gutter-sm">
              {FAMILY_MEMBERS.map((member) => {
                const active = taggedPeople.includes(member.id);
                return (
                  <button
                    key={member.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => togglePerson(member.id)}
                    className={`inline-flex items-center gap-gutter-xs pl-gutter-xs pr-gutter-md py-gutter-xs rounded-full border transition-colors whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                      active
                        ? 'bg-light-primary text-light-on-primary border-light-primary'
                        : 'bg-light-surface-container-low text-light-on-surface-variant border-light-outline-variant hover:bg-light-surface-container'
                    }`}
                  >
                    <SafeImage
                      src={member.avatar}
                      alt={member.shortName}
                      fallbackLabel={member.shortName.slice(0, 1)}
                      className="w-6 h-6 rounded-full object-cover"
                    />
                    <span className="font-label text-label-md">{member.shortName}</span>
                  </button>
                );
              })}
            </div>
          </section>

          {/* Caption Field */}
          <section className="flex flex-col gap-gutter-sm" aria-labelledby="caption-label">
            <label
              id="caption-label"
              htmlFor="moment-caption"
              className="font-title text-title-md text-light-on-surface"
            >
              コメント
            </label>
            <textarea
              id="moment-caption"
              rows={3}
              value={caption}
              onChange={(e) => setCaption(e.target.value)}
              placeholder="この瞬間のメモを入力..."
              className="w-full rounded-md bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-gutter-sm font-body text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:outline-none focus:ring-1 focus:ring-light-primary"
            />
          </section>

          {/* Subscriber Notification Toggle Card */}
          <section
            className="bg-light-surface-container-low border border-light-outline-variant rounded-md px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md"
            aria-label="通知設定"
          >
            <div className="flex items-center gap-gutter-sm min-w-0">
              <Icon
                name="notifications_active"
                size={20}
                filled={notifySubscribers}
                className={notifySubscribers ? 'text-light-primary' : 'text-light-outline'}
              />
              <div className="flex flex-col min-w-0">
                <span className="font-title text-title-sm text-light-on-surface">
                  登録済みの家族に通知
                </span>
                <span className="font-body text-body-sm text-light-on-surface-variant tabular-nums">
                  家族{activeSubscriberCount}人にポップアップ通知が届きます
                </span>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={notifySubscribers}
              aria-label="登録済みの家族に通知する"
              onClick={() => setNotifySubscribers((prev) => !prev)}
              className={`w-11 h-6 rounded-full p-gutter-xs flex items-center transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                notifySubscribers
                  ? 'bg-light-primary justify-end'
                  : 'bg-light-outline-variant justify-start'
              }`}
            >
              <span className="w-4 h-4 rounded-full bg-light-on-primary block" />
            </button>
          </section>

          {/* Primary Submit Button */}
          <button
            type="button"
            onClick={handleSubmit}
            className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            <Icon name="publish" size={20} />
            <span>タイムラインに投稿</span>
          </button>
        </div>
      </div>
    </div>
  );
}
