import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** One request for the master key, which the device that made it reads until it is answered. */
export const GET: RequestHandler = event =>
  relay(
    event,
    `/device-approvals/${encodeURIComponent(event.params.request)}`,
    'accounts',
  );
