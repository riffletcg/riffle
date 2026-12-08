import {act} from '#lib/server/service.ts';
import {targetOf} from '../moderated.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** Reads what the notice is about, as the link to the page names it. A notice needs no account. */
export function load({url}: PageServerLoadEvent) {
  return {target: targetOf(url.searchParams)};
}

export const actions = {
  /** Sends the notice, and hands back its number for any letter about it. */
  notice: async event => {
    const form = await event.request.formData();
    const field = (name: string) => String(form.get(name) ?? '');
    const {refused, data} = await act<{takedown_id: string}>(
      event,
      '/takedowns',
      {
        method: 'POST',
        area: 'moderation',
        body: {
          kind: field('kind'),
          target_id: field('id'),
          work: field('work'),
          claimant_name: field('name'),
          claimant_address: field('address'),
          claimant_phone: field('phone'),
          claimant_email: field('email'),
          good_faith: form.get('good_faith') === 'yes',
          accurate: form.get('accurate') === 'yes',
          signature: field('signature'),
        },
      },
    );
    if (refused) {
      return refused;
    }
    return {received: data.takedown_id};
  },
} satisfies Actions;
