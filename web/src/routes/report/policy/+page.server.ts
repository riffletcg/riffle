import {
  DMCA_AGENT_ADDRESS,
  DMCA_AGENT_NAME,
  DMCA_AGENT_PHONE,
} from '$app/env/private';
import {ask} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

/** How long the review queue keeps people waiting, as the service says. */
interface QueueWait {
  oldest_seconds: number | null;
  objective_seconds: number;
}

/**
 * Reads how long the oldest held text has waited for a person, which the
 * policy shows where the service answers, and the designated copyright
 * agent, once one is registered.
 */
export async function load(event: PageServerLoadEvent) {
  const wait = await ask<QueueWait>(event, '/wait', {area: 'moderation'});
  return {
    waited:
      'data' in wait
        ? wait.data.oldest_seconds === null
          ? ('none' as const)
          : Math.floor(wait.data.oldest_seconds / 86_400)
        : undefined,
    agent:
      DMCA_AGENT_NAME && DMCA_AGENT_ADDRESS && DMCA_AGENT_PHONE
        ? {
            name: DMCA_AGENT_NAME,
            address: DMCA_AGENT_ADDRESS,
            phone: DMCA_AGENT_PHONE,
          }
        : undefined,
  };
}
