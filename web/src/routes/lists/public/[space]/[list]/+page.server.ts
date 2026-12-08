import {sharedListPage} from '#lib/server/people.ts';
import {ask} from '#lib/server/service.ts';
import type {Shared} from '#lib/components/social/lists.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * Reads a list someone shared, as the reader may read it: one made public,
 * or one shared with a group the reader is in.
 */
export async function load(event: PageServerLoadEvent) {
  const {space, list} = event.params;
  const shared = await ask<Shared>(
    event,
    `/spaces/${encodeURIComponent(space)}/lists/${encodeURIComponent(list)}`,
    {area: 'lists'},
  );
  return sharedListPage(event, shared);
}
