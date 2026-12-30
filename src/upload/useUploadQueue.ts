import { useEffect, useState, useSyncExternalStore } from 'react';
import { api, uploadBlobWithProgress } from '../api/client';
import { createMediaThumbnail, thumbnailMimeType } from '../utils/media';
import { screenCopies } from '../utils/screenCopy';
import { UploadQueue, type QueueState } from './queue';
import { md5 } from './md5';
import { isFinal, sendFile, withRetries } from './sendFile';
import { readTakenAt } from './takenAt';

/** The queue of this page. It keeps working while other screens are open. */
export function useUploadQueue(): UploadQueue {
  const [queue] = useState(
    () =>
      new UploadQueue({
        api,
        sendFile,
        withRetries,
        isFinal,
        uploadBlob: uploadBlobWithProgress,
        createThumbnail: createMediaThumbnail,
        thumbnailMimeType,
        readTakenAt,
        makeScreenCopy: (id, file) => screenCopies.fromFile(id, file),
        md5,
        storage: window.localStorage,
      }),
  );
  // Only yes or no: the whole app is drawn again when one of these changes.
  const unposted = useSyncExternalStore(
    queue.subscribe,
    () => queue.getState().items.length > 0,
  );
  const busy = useQueueBusy(queue);

  // Closing the page would lose what is not posted yet.
  useEffect(() => {
    if (!unposted) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [unposted]);

  // A locked phone stops sending. The browser gives the screen back when the page is hidden.
  useEffect(() => {
    if (!busy || !navigator.wakeLock) return;
    let lock: WakeLockSentinel | undefined;
    let over = false;
    const keepAwake = async () => {
      if (document.hidden) return;
      const got = await navigator.wakeLock.request('screen').catch(() => undefined);
      if (over) void got?.release();
      else lock = got;
    };
    void keepAwake();
    document.addEventListener('visibilitychange', keepAwake);
    return () => {
      over = true;
      document.removeEventListener('visibilitychange', keepAwake);
      void lock?.release();
    };
  }, [busy]);

  return queue;
}

/** Whether anything is on its way or about to be. */
export function useQueueBusy(queue: UploadQueue): boolean {
  return useSyncExternalStore(queue.subscribe, () => {
    const { posting, items } = queue.getState();
    return posting || items.some((i) => ['checking', 'waiting', 'sending'].includes(i.status));
  });
}

export function useQueueState(queue: UploadQueue): QueueState {
  return useSyncExternalStore(queue.subscribe, queue.getState);
}
