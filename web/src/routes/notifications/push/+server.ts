import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** Passes on the service's public key, which a browser subscribes to push with. */
export const GET: RequestHandler = event =>
  relay(event, '/push/key', 'notifications');
