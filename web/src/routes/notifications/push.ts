/** Push to this browser: whether it can have it, its subscription, and asking for one. */
import {dev} from '$app/env';
import {resolve} from '$app/paths';
import {failed, readProblem, type Problem} from '#lib/problems.ts';

/** Says whether this browser can be sent notices while no page of the site is open. */
export const canPush = () =>
  'serviceWorker' in navigator &&
  'PushManager' in window &&
  'Notification' in window;

/** The address this browser's push subscription sends to, if it has one. */
export async function pushedTo(): Promise<string | undefined> {
  const registration = await navigator.serviceWorker.getRegistration();
  const subscription = await registration?.pushManager.getSubscription();
  return subscription?.endpoint;
}

/**
 * Asks the reader's leave to show notices, registers the worker that shows
 * them, and subscribes this browser with the service's key. Returns the
 * subscription as the service takes it, or why there is none.
 */
export async function subscribe(): Promise<
  {subscription: string} | {problem: Problem} | {denied: true}
> {
  if ((await Notification.requestPermission()) !== 'granted') {
    return {denied: true};
  }
  const answer = await fetch(resolve('/notifications/push'));
  if (!answer.ok) {
    return {problem: await readProblem(answer)};
  }
  const {key} = await answer.json();
  try {
    // The framework builds the worker at the root, and only the address it serves differs by base.
    const registration = await navigator.serviceWorker.register(
      `${resolve('/')}service-worker.js`,
      {type: dev ? 'module' : 'classic'},
    );
    await navigator.serviceWorker.ready;
    const subscription = await registration.pushManager.subscribe({
      userVisibleOnly: true,
      // The service writes its key in base64url, which the browser reads as it is.
      applicationServerKey: key,
    });
    return {subscription: JSON.stringify(subscription)};
  } catch {
    return {problem: failed};
  }
}

/** Ends this browser's push subscription, if its address is the one given. */
export async function unsubscribe(endpoint: string) {
  const registration = await navigator.serviceWorker.getRegistration();
  const subscription = await registration?.pushManager.getSubscription();
  if (subscription?.endpoint === endpoint) {
    await subscription.unsubscribe();
  }
}
