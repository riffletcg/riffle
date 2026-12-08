import {signedInAs} from '#lib/server/account.ts';
import {namesOf} from '#lib/server/people.ts';
import {act, answered, ask, type Page} from '#lib/server/service.ts';
import {pageQuery} from '../moderated.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** Reads a page of the people the reader blocked, with their names where the reader may see them. */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const query = pageQuery(event.url.searchParams.get('page'));
  const blocked = answered(
    await ask<Page<string>>(event, `/blocks${query}`, {area: 'moderation'}),
  );
  return {
    me: me.user_id,
    blocked: blocked.items,
    next: blocked.next_page_token ?? undefined,
    names: await namesOf(event, blocked.items),
  };
}

export const actions = {
  /** Stops blocking someone. */
  unblock: async event => {
    const form = await event.request.formData();
    const user = encodeURIComponent(String(form.get('user') ?? ''));
    const {refused} = await act(event, `/blocks/${user}`, {
      method: 'DELETE',
      area: 'moderation',
    });
    return refused ?? {unblocked: true};
  },
} satisfies Actions;
