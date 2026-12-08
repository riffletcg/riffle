import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/**
 * Passes on the service's live stream of what changes at an event, each
 * change named by its number, and the last one the browser heard, so a
 * stream opened again hears first what it missed.
 */
export const GET: RequestHandler = event =>
  relay(event, `/${encodeURIComponent(event.params.event)}/stream`, 'events');
