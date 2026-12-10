/** The count of unread notices beside the header, kept current while a page is open. */
import {resolve} from '$app/paths';
import {get, writable} from 'svelte/store';

/** Whether the reader is signed in, and how many of their newest notices are unread. */
export const unread = writable({signedIn: false, count: 0, more: false});

// What else wants to know when a notice arrives, such as the list of notices.
const listeners = new Set<() => void>();

/** Asks the site again how many notices are unread. */
export async function countUnread() {
  try {
    const response = await fetch(resolve('/notifications/unread'));
    const counted = await response.json();
    unread.set({
      signedIn: counted.signedIn === true,
      count: Number(counted.unread) || 0,
      more: counted.more === true,
    });
  } catch {
    // A count that cannot be read stays as it was.
  }
}

/** Calls a function each time a notice arrives while the page is open, and returns how to stop. */
export function onNotice(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * Counts the unread notices now and again whenever the service says a new one
 * arrived, for as long as a signed-in reader has the site open. Returns how
 * to stop.
 */
export function watchUnread() {
  let stream: EventSource | undefined;
  let stopped = false;
  void countUnread().then(() => {
    if (get(unread).signedIn && !stopped) {
      stream = new EventSource(resolve('/notifications/stream'));
      stream.addEventListener('notice', () => {
        void countUnread();
        listeners.forEach(listener => listener());
      });
    }
  });
  return () => {
    stopped = true;
    stream?.close();
  };
}
