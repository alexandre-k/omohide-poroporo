import type { SkippedFile, UploadQueue } from '../upload/queue';
import { Icon } from './Icon';
import { SafeImage } from './SafeImage';

interface SkippedFilesProps {
  queue: UploadQueue;
  skipped: SkippedFile[];
}

/** The files left out because the album has the very same ones, each with a way back in. */
export function SkippedFiles({ queue, skipped }: SkippedFilesProps) {
  return (
    <section
      role="status"
      className="rounded-md bg-light-surface-container-low border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm"
    >
      <div className="flex items-start justify-between gap-gutter-sm">
        <p className="font-body text-body-md text-light-on-surface text-pretty">
          まったく同じものがあったので、{skipped.length}件は外しました。
        </p>
        <button
          type="button"
          onClick={() => queue.dismissSkipped()}
          aria-label="この案内を閉じる"
          className="inline-flex items-center justify-center w-8 h-8 rounded-full text-light-on-surface-variant hover:bg-light-surface-container shrink-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
        >
          <Icon name="close" size={18} />
        </button>
      </div>
      <ul className="flex gap-gutter-sm overflow-x-auto no-scrollbar">
        {skipped.map((item) => (
          <li key={item.id} className="w-28 shrink-0 flex flex-col gap-gutter-xs">
            <SafeImage
              src={item.imageUrl ?? ''}
              alt={item.file.name}
              className="w-28 h-20 rounded object-cover"
            />
            <span className="font-body text-body-sm text-light-on-surface-variant">
              {item.imageUrl ? 'アルバムにあります' : '2回選んでいます'}
            </span>
            <button
              type="button"
              onClick={() => queue.addAnyway(item.id)}
              className="px-gutter-sm py-gutter-sm rounded-full border border-light-outline-variant bg-light-surface-container-lowest text-light-primary font-label text-label-md hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
            >
              それでも追加
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
