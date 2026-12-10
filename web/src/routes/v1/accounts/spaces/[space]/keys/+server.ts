import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

const path = (space: string) => `/spaces/${encodeURIComponent(space)}/keys`;

/** A space's wrapped keys, which a device reads to open its rows and adds to once. */
export const GET: RequestHandler = event =>
  relay(event, path(event.params.space), 'accounts');
export const POST: RequestHandler = event =>
  relay(event, path(event.params.space), 'accounts');
