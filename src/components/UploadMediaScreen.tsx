import { useEffect, useRef, useState } from 'react';
import { api, uploadBlobWithProgress, type InitUploadResponse } from '../api/client';
import { useFamily } from '../family';
import type { MediaType, MemberId, MomentItem } from '../types';
import { isFinal, sendFile } from '../upload/sendFile';
import { createMediaThumbnail, thumbnailMimeType } from '../utils/media';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface MediaCandidate {
  id: string;
  file: File;
  previewUrl: string;
  alt: string;
  type: MediaType;
}

/** What the upload is doing. `sentBytes` counts while the file itself is on its way. */
type UploadStep =
  | { name: 'preparing' }
  | { name: 'sending'; sentBytes: number; totalBytes: number }
  | { name: 'storing' }
  | { name: 'posting' };

const megabytes = (bytes: number) => (bytes / 1_000_000).toFixed(1);

function describeStep(step: UploadStep): { label: string; percent: number } {
  switch (step.name) {
    case 'preparing':
      return { label: '準備しています…', percent: 3 };
    case 'sending':
      return {
        label: `送信中… ${megabytes(step.sentBytes)} / ${megabytes(step.totalBytes)} MB`,
        percent: 5 + Math.floor((step.sentBytes / Math.max(1, step.totalBytes)) * 85),
      };
    case 'storing':
      return { label: '送信しました。保存しています…', percent: 93 };
    case 'posting':
      return { label: 'タイムラインに投稿しています…', percent: 97 };
  }
}

interface UploadMediaScreenProps {
  activeSubscriberCount: number;
  onMomentCreated: (moment: MomentItem, notifySubscribers: boolean) => void;
  onViewTimeline: () => void;
}

export function UploadMediaScreen({
  activeSubscriberCount,
  onMomentCreated,
  onViewTimeline,
}: UploadMediaScreenProps) {
  const { name: familyName, members } = useFamily();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  // The upload that failed last, so that trying again goes on with it and does not store the
  // file twice.
  const unfinishedRef = useRef<{
    mediaId: string;
    init: InitUploadResponse;
    fileStored: boolean;
  } | null>(null);
  const previewUrlsRef = useRef(new Set<string>());
  const [candidates, setCandidates] = useState<MediaCandidate[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [taggedPeople, setTaggedPeople] = useState<MemberId[]>([]);
  const [caption, setCaption] = useState('');
  const [notifySubscribers, setNotifySubscribers] = useState(true);
  const [step, setStep] = useState<UploadStep | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [showSuccessToast, setShowSuccessToast] = useState(false);

  const selectedMedia =
    candidates.find((c) => c.id === selectedId) ?? candidates[0] ?? null;

  const uploading = step !== null;
  const progress = step && describeStep(step);

  // Frees the previews of files that are no longer listed, and only those.
  useEffect(() => {
    const listed = new Set(candidates.map((item) => item.previewUrl));
    for (const url of previewUrlsRef.current) {
      if (!listed.has(url)) URL.revokeObjectURL(url);
    }
    previewUrlsRef.current = listed;
  }, [candidates]);
  useEffect(
    () => () => {
      for (const url of previewUrlsRef.current) URL.revokeObjectURL(url);
    },
    [],
  );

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

    const added: MediaCandidate[] = files.map((file, index) => ({
      id: `local-${Date.now()}-${index}`,
      file,
      previewUrl: URL.createObjectURL(file),
      alt: file.name,
      type: file.type.startsWith('video/') ? 'video' : 'photo',
    }));

    setCandidates((prev) => [...added, ...prev].slice(0, 10));
    setSelectedId(added[0].id);
    setErrorMsg(null);
    e.target.value = '';
  };

  const handleSubmit = async () => {
    if (!selectedMedia || uploading) return;
    const { file } = selectedMedia;
    const mimeType = file.type || 'application/octet-stream';
    setStep({ name: 'preparing' });
    setErrorMsg(null);

    try {
      // Made while the file is on its way, so that it never holds the upload up.
      const thumbnail = createMediaThumbnail(file);
      let upload = unfinishedRef.current;
      const again = upload?.mediaId === selectedMedia.id;
      if (upload?.mediaId !== selectedMedia.id) {
        const init = await api.initUpload({
          mime_type: mimeType,
          thumb_mime_type: thumbnailMimeType(),
          media_type: selectedMedia.type,
          size_bytes: file.size,
        });
        upload = { mediaId: selectedMedia.id, init, fileStored: false };
      }
      const { init } = upload;
      // A presigned URL expires, and sending to it again only overwrites the same object.
      if (init.media.mode !== 'presigned_put') unfinishedRef.current = upload;

      if (!upload.fileStored) {
        setStep({ name: 'sending', sentBytes: 0, totalBytes: file.size });
        const showProgress = (sentBytes: number) =>
          setStep(
            sentBytes < file.size
              ? { name: 'sending', sentBytes, totalBytes: file.size }
              : { name: 'storing' },
          );
        await sendFile(init, file, mimeType, showProgress, undefined, again);
        upload.fileStored = true;
      }

      setStep({ name: 'posting' });
      const { blob, durationSec } = await thumbnail;
      const hasThumb = blob !== null && init.thumb !== null;
      if (hasThumb) await uploadBlobWithProgress(init.thumb!, blob, blob.type);

      const created = await api.commitMoment({
        upload_id: init.upload_id,
        duration_sec: durationSec,
        has_thumb: hasThumb,
        people: taggedPeople,
        caption: caption.trim() || '新しい思い出を追加しました。',
        notify_subscribers: notifySubscribers,
      });

      unfinishedRef.current = null;
      onMomentCreated(created, notifySubscribers);
      setCandidates((prev) => prev.filter((item) => item.id !== selectedMedia.id));
      setSelectedId(null);
      setCaption('');
      setShowSuccessToast(true);
      window.scrollTo({ top: 0, behavior: 'smooth' });
    } catch (err) {
      // The server will not take this upload any more, so the next try starts over.
      if (isFinal(err)) unfinishedRef.current = null;
      setErrorMsg(err instanceof Error ? err.message : 'アップロードに失敗しました。');
    } finally {
      setStep(null);
    }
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
          {familyName}のタイムラインに共有する写真や動画を選びましょう。
        </p>
      </section>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-gutter-xl items-start">
        {/* Selected Media Preview & Thumbnail Strip */}
        <section
          className="lg:col-span-6 w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-md shadow-sm flex flex-col gap-gutter-md"
          aria-label="選択した写真と動画"
        >
          <div className="relative w-full aspect-[4/3] rounded bg-light-surface-container overflow-hidden flex items-center justify-center">
            {!selectedMedia ? (
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                className="flex flex-col items-center gap-gutter-sm text-light-on-surface-variant hover:text-light-primary transition-colors"
              >
                <Icon name="add_photo_alternate" size={36} className="text-light-primary" />
                <span className="font-label text-label-md">写真や動画を選択</span>
              </button>
            ) : selectedMedia.type === 'video' ? (
              <video
                src={selectedMedia.previewUrl}
                controls
                className="w-full h-full object-cover"
              />
            ) : (
              <SafeImage
                src={selectedMedia.previewUrl}
                alt={selectedMedia.alt}
                className="w-full h-full object-cover"
              />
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
              const active = selectedMedia?.id === item.id;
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
                  {item.type === 'video' ? (
                    <video
                      src={item.previewUrl}
                      muted
                      className="w-full h-full object-cover"
                    />
                  ) : (
                    <SafeImage
                      src={item.previewUrl}
                      alt={item.alt}
                      className="w-full h-full object-cover"
                    />
                  )}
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
              {members.map((member) => {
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
            {taggedPeople.length === 0 && (
              <p className="font-body text-body-sm text-light-on-surface-variant">
                選択しない場合は、あなたのアルバムに追加されます。
              </p>
            )}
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

          {errorMsg && (
            <p role="alert" className="font-body text-body-sm text-light-error">
              {errorMsg}
            </p>
          )}

          {progress && (
            <div className="flex flex-col gap-gutter-xs">
              <p
                role="status"
                className="font-body text-body-sm text-light-on-surface-variant tabular-nums"
              >
                {progress.label}
              </p>
              <div className="w-full bg-light-surface-container-low rounded-full h-2 overflow-hidden">
                <div
                  className={`bg-light-primary h-full transition-all duration-200 ${
                    step?.name === 'sending' ? '' : 'animate-pulse'
                  }`}
                  style={{ width: `${progress.percent}%` }}
                />
              </div>
            </div>
          )}

          {/* Primary Submit Button */}
          <button
            type="button"
            disabled={!selectedMedia || uploading}
            onClick={handleSubmit}
            className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-xl py-gutter-md rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            <Icon name="publish" size={20} />
            <span>
              {progress
                ? `アップロード中... ${progress.percent}%`
                : errorMsg
                  ? 'もう一度投稿する'
                  : 'タイムラインに投稿'}
            </span>
          </button>
        </div>
      </div>
    </div>
  );
}
