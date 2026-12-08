import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** A new device's request for a device already unlocked to send it the master key. */
export const POST: RequestHandler = event =>
  relay(event, '/device-approvals', 'accounts');
