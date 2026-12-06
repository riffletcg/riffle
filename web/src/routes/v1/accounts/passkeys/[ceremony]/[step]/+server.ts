import {error} from '@sveltejs/kit';
import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

const ceremonies = ['authentication', 'registration'];
const steps = ['start', 'finish'];

/**
 * Passes one step of a passkey ceremony from the browser to the service, and
 * the service's answer back.
 *
 * The browser's passkey script can ask only its own origin, so the four
 * requests of the two ceremonies come through here. Nothing else does.
 */
export const POST: RequestHandler = async event => {
  const {ceremony, step} = event.params;
  if (!ceremonies.includes(ceremony) || !steps.includes(step)) {
    error(404);
  }
  return relay(event, `/passkeys/${ceremony}/${step}`, 'accounts');
};
