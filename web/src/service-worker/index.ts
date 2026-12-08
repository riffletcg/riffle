/**
 * The worker that shows a notice the service pushes while no page of the
 * site is open. It is registered only when a reader asks for push on the
 * notifications page, and it keeps and intercepts nothing: each push is
 * shown, and opening it opens the notifications.
 *
 * A push carries the notice's kind and the service's one-line summary, and
 * nothing private (design page 05, `notifications`).
 */
import {self as worker} from '$app/service-worker';
import site from '../../messages/en/site.json';

worker.addEventListener('push', event => {
  const {summary} = (event.data?.json() ?? {}) as {summary?: string};
  event.waitUntil(
    worker.registration.showNotification(site['site.name'], {body: summary}),
  );
});

worker.addEventListener('notificationclick', event => {
  event.notification.close();
  event.waitUntil(worker.clients.openWindow('/notifications'));
});
