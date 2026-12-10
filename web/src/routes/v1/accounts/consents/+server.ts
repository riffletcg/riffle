import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** The account's consents, which a device reads for the private sets it sends readable by the service. */
export const GET: RequestHandler = event =>
  relay(event, '/consents', 'accounts');
