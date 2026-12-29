import { requestJson } from '../api/client';

export interface PushStatus {
  /** The server's public key. */
  key: string;
  /** Notifications already reach this person, on this phone or another one. */
  receiving: boolean;
}

export const pushApi = {
  status: () => requestJson<PushStatus>('/api/push'),
  subscribe: (subscription: PushSubscriptionJSON) =>
    requestJson<{ ok: boolean }>('/api/push/subscription', {
      method: 'PUT',
      body: JSON.stringify({ endpoint: subscription.endpoint, keys: subscription.keys }),
    }),
  unsubscribe: () =>
    requestJson<{ ok: boolean }>('/api/push/subscription', { method: 'DELETE' }),
  getNumber: () => requestJson<{ number: string }>('/api/auth/number', { method: 'POST' }),
  redeemNumber: (number: string) =>
    requestJson<{ ok: boolean }>('/api/auth/number/redeem', {
      method: 'POST',
      body: JSON.stringify({ number }),
    }),
};

/** Before the button can be pressed: the iPhone asks only if nothing slow comes in between. */
export async function prepare(): Promise<ServiceWorkerRegistration> {
  await navigator.serviceWorker.register('/sw.js');
  return navigator.serviceWorker.ready;
}

/** Call directly from a tap. False when the person did not allow it. */
export async function turnOn(worker: ServiceWorkerRegistration, key: string): Promise<boolean> {
  if ((await Notification.requestPermission()) !== 'granted') return false;
  await register(worker, key);
  return true;
}

export async function turnOff(): Promise<void> {
  await pushApi.unsubscribe();
  const worker = await navigator.serviceWorker.getRegistration();
  await (await worker?.pushManager.getSubscription())?.unsubscribe();
}

/**
 * On each visit of a phone where notifications were turned on: tells the server again, because
 * either side may have lost the subscription. Returns whether they are still allowed.
 */
export async function keepOn(key: string): Promise<boolean> {
  if (Notification.permission !== 'granted') {
    await pushApi.unsubscribe();
    return false;
  }
  await register(await prepare(), key);
  return true;
}

async function register(worker: ServiceWorkerRegistration, key: string): Promise<void> {
  let subscription = await worker.pushManager.getSubscription();
  if (subscription && !hasKey(subscription, key)) {
    await subscription.unsubscribe();
    subscription = null;
  }
  subscription ??= await worker.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: key,
  });
  await pushApi.subscribe(subscription.toJSON());
}

function hasKey(subscription: PushSubscription, key: string): boolean {
  const used = subscription.options.applicationServerKey;
  // A browser that does not tell gets the benefit of the doubt.
  return !used || toBase64Url(new Uint8Array(used)) === key;
}

export function toBase64Url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
}
