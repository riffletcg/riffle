import {fail} from '@sveltejs/kit';
import {keepReturn, ownPath} from '#lib/server/account.ts';
import {ask} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** Reads the page of the site's own to go back to once signed in, if one is named. */
export function load({url}: PageServerLoadEvent) {
  return {back: ownPath(url.searchParams.get('return'))};
}

export const actions = {
  /**
   * Asks the service to email a sign-in link to the address in the form, and
   * keeps the page to go back to for when the link is opened.
   */
  default: async event => {
    const form = await event.request.formData();
    const email = String(form.get('email') ?? '');
    const answer = await ask(event, '/email-links', {
      method: 'POST',
      body: {email},
    });
    if ('problem' in answer) {
      return fail(answer.status, {email, problem: answer.problem});
    }
    const back = ownPath(form.get('return'));
    if (back) {
      keepReturn(event.cookies, back);
    }
    return {email, sent: true};
  },
} satisfies Actions;
