import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** Sends a new device the master key, which an unlocked page has sealed to that device's key. */
export const POST: RequestHandler = event =>
  relay(
    event,
    `/device-approvals/${encodeURIComponent(event.params.request)}/approve`,
    'accounts',
  );
