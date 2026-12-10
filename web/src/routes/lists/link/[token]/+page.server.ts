import {sharedListPage} from '#lib/server/people.ts';
import {ask} from '#lib/server/service.ts';
import type {Shared} from '#lib/components/social/lists.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * Reads the list a secret link is to, for anyone who holds the link, signed
 * in or not. A link that was removed, or whose list is no longer shared by
 * link, moderation holds, or the reader blocked the owner of, opens nothing.
 */
export async function load(event: PageServerLoadEvent) {
  const linked = await ask<Shared>(
    event,
    `/linked/${encodeURIComponent(event.params.token)}`,
    {area: 'lists'},
  );
  return sharedListPage(event, linked);
}
