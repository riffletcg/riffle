/** Times on the events pages: in UTC, which the server knows, and in the reader's own time once scripts run. */
import {t} from '#lib/words.ts';

/**
 * Says when something happens in UTC, and with `local`, which a page sets
 * once its scripts run, in the reader's own time beside it when that differs.
 */
export function when(at: string, local: boolean) {
  const moment = new Date(at);
  const here = local && moment.getTimezoneOffset() !== 0;
  return t(here ? 'events.whenHere' : 'events.when', {at: moment});
}
