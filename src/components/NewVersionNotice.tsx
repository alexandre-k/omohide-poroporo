import { useQueueState } from '../upload/useUploadQueue';
import type { UploadQueue } from '../upload/queue';
import { Icon } from './Icon';

/** Loading the page again would lose the photos that are not posted yet, so it waits for them. */
export function NewVersionNotice({
  show,
  queue,
  onLoad,
}: {
  show: boolean;
  queue: UploadQueue;
  onLoad: () => void;
}) {
  const handleLoad = () => {
    onLoad();
    window.location.reload();
  };
  const hasUploads = useQueueState(queue).items.length > 0;
  // The live region is there before its text, or a screen reader stays silent.
  return <div role="status">{show && !hasUploads && <NewVersion onLoad={handleLoad} />}</div>;
}

function NewVersion({ onLoad }: { onLoad: () => void }) {
  return (
    <div className="pointer-events-auto flex items-center justify-between gap-gutter-sm rounded-md bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant shadow-lg pl-gutter-lg pr-gutter-sm py-gutter-sm">
      <p className="font-title text-title-sm text-pretty">アルバムが新しくなりました</p>
      <button
        type="button"
        onClick={onLoad}
        className="shrink-0 inline-flex items-center gap-gutter-xs h-11 px-gutter-lg rounded-full bg-light-primary text-light-on-primary whitespace-nowrap focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
      >
        <Icon name="refresh" size={20} />
        <span className="font-label text-label-md">更新する</span>
      </button>
    </div>
  );
}
