import {error} from '@sveltejs/kit';
import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

// The sync routes a device uses: sending changes, asking for what it lacks,
// comparing digests, and hearing of changes as they are accepted.
const routes = ['changes', 'digests', 'stream'];

const handler: RequestHandler = event => {
  const {space, rest} = event.params;
  if (!routes.includes(rest)) {
    error(404);
  }
  return relay(
    event,
    `/${encodeURIComponent(space)}/${rest}${event.url.search}`,
    'sync',
  );
};

export const GET = handler;
export const POST = handler;
