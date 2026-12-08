import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** Passes on the service's live stream of new notices, each named by its place in the list. */
export const GET: RequestHandler = event =>
  relay(event, '/stream', 'notifications');
