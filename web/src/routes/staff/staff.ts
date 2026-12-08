/** How the staff pages read the service's staff routes, which answer only staff. */
import {error, type RequestEvent} from '@sveltejs/kit';
import {answered, ask, type Call} from '#lib/server/service.ts';

type Event = Pick<RequestEvent, 'request' | 'cookies'>;

/**
 * Reads one of an area's staff routes, the moderation area's unless another
 * is named. The service answers only
 * a staff account signed in with a passkey. To anyone else a staff page does
 * not exist; a staff account signed in another way is read nothing, and the
 * page asks it to sign in with its passkey. The page that reads sets
 * `Cache-Control: no-store`, once.
 */
export async function staffRead<T>(
  event: Event,
  path: string,
  area: Call['area'] = 'moderation',
): Promise<T | undefined> {
  const answer = await ask<T>(event, path, {area});
  if ('problem' in answer && answer.status === 403) {
    const me = await ask<{staff?: boolean}>(event, '/me');
    if ('data' in me && me.data.staff) {
      return undefined;
    }
  }
  if ('problem' in answer && [401, 403].includes(answer.status)) {
    error(404);
  }
  return answered(answer);
}
