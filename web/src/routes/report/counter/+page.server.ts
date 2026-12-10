import {signedInAs} from '#lib/server/account.ts';
import {act, ask} from '#lib/server/service.ts';
import {isId, type AuthorTakedown} from '../moderated.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/**
 * Reads the copyright notice the address names, as its author reads it: the
 * claimant's name and the work, never their address, phone, or email. A
 * number that names no notice about the reader's own text finds nothing.
 */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  const number = event.url.searchParams.get('notice') ?? undefined;
  if (!me || !isId(number)) {
    return {me: me?.user_id, number, notice: undefined, problem: undefined};
  }
  const read = await ask<AuthorTakedown>(
    event,
    `/takedowns/${encodeURIComponent(number)}`,
    {area: 'moderation'},
  );
  return {
    me: me.user_id,
    number,
    notice: 'data' in read ? read.data : undefined,
    problem: 'problem' in read ? read.problem : undefined,
  };
}

export const actions = {
  /**
   * Answers the copyright notice the address names, about the reader's own
   * text, with what 512(g)(3) asks.
   */
  answer: async event => {
    const form = await event.request.formData();
    const field = (name: string) => String(form.get(name) ?? '');
    const notice = encodeURIComponent(
      event.url.searchParams.get('notice') ?? '',
    );
    const {refused} = await act<AuthorTakedown>(
      event,
      `/takedowns/${notice}/counter-notice`,
      {
        method: 'POST',
        area: 'moderation',
        body: {
          name: field('name'),
          address: field('address'),
          phone: field('phone'),
          mistake: form.get('mistake') === 'yes',
          consent: form.get('consent') === 'yes',
          signature: field('signature'),
        },
      },
    );
    return refused ?? {answered: true};
  },
} satisfies Actions;
