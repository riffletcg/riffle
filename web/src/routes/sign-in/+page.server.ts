import {fail} from '@sveltejs/kit';
import {ask} from '#lib/server/service.ts';
import type {Actions} from './$types';

export const actions = {
  /** Asks the service to email a sign-in link to the address in the form. */
  default: async event => {
    const email = String((await event.request.formData()).get('email') ?? '');
    const answer = await ask(event, '/email-links', {
      method: 'POST',
      body: {email},
    });
    if ('problem' in answer) {
      return fail(answer.status, {email, problem: answer.problem});
    }
    return {email, sent: true};
  },
} satisfies Actions;
