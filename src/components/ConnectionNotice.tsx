import { useSyncExternalStore } from 'react';
import { connection, type Trouble } from '../upload/connection';
import { useQueueBusy } from '../upload/useUploadQueue';
import type { UploadQueue } from '../upload/queue';
import { Icon } from './Icon';

/** Shows on any screen that an upload waits for the network, and that it goes on by itself. */
export function ConnectionNotice({ queue }: { queue: UploadQueue }) {
  const busy = useQueueBusy(queue);
  const trouble = useTrouble();
  // The live region is there before its text, or a screen reader stays silent.
  return <div role="status">{busy && trouble && <WaitingForNetwork trouble={trouble} />}</div>;
}

export function useTrouble(): Trouble | null {
  return useSyncExternalStore(connection.subscribe, connection.getTrouble);
}

export function WaitingForNetwork({ trouble }: { trouble: Trouble }) {
  return (
    <div className="flex items-start gap-gutter-sm rounded-md bg-light-error-container text-light-on-error-container px-gutter-lg py-gutter-md">
      <Icon name="wifi_off" size={20} />
      <div className="flex flex-col gap-gutter-xs min-w-0 text-pretty">
        <p className="font-title text-title-sm">
          {trouble === 'offline'
            ? 'インターネットにつながっていません'
            : 'いま、アルバムにつながりません'}
        </p>
        <p className="font-body text-body-sm">
          つながりしだい、自動で続きを送ります。選んだ家族やコメントは、そのまま残っています。アルバムは開いたままにしてください。
        </p>
      </div>
    </div>
  );
}
