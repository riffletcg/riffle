import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** Stores the master key as a passkey's secret wraps it, so the passkey unlocks a new device. */
export const PUT: RequestHandler = event =>
  relay(
    event,
    `/keys/passkeys/${encodeURIComponent(event.params.credential)}`,
    'accounts',
  );
