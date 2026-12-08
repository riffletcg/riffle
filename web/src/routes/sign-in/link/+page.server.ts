import {fail} from '@sveltejs/kit';
import type {Problem} from '#lib/problems.ts';
import {takeReturn} from '#lib/server/account.ts';
import {ask} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

// The oldest age the form takes, so that a slip of the keys is caught here.
const oldest = 150;

// The age in the form was not a whole number of years, which the site checks.
const ageInvalid: Problem = {code: 'site.age_invalid', params: {}};

/**
 * Shows the page a sign-in link opens. Nothing is redeemed here: a mail
 * scanner opens links too, and a link works once.
 */
export function load({url, setHeaders}: PageServerLoadEvent) {
  setHeaders({'Cache-Control': 'no-store'});
  return {held: url.searchParams.has('token'), oldest};
}

export const actions = {
  /**
   * Redeems the link, with the age of someone it makes an account for. A
   * link that confirms a new address signs nobody in, and says so.
   */
  default: async event => {
    const token = event.url.searchParams.get('token') ?? '';
    const given = (await event.request.formData()).get('age');
    const years =
      typeof given === 'string' && /^\d{1,3}$/.test(given.trim())
        ? Number(given)
        : undefined;
    const age = years !== undefined && years <= oldest ? years : undefined;
    const answer = await ask(event, '/email-links/redeem', {
      method: 'POST',
      body: {token, age},
    });
    if (!('problem' in answer)) {
      return answer.data === undefined
        ? {step: 'changed' as const}
        : {step: 'done' as const, back: takeReturn(event.cookies)};
    }
    const {status, problem} = answer;
    if (problem.code === 'accounts.age_required') {
      // The link is not used up: it is sent again with an age.
      return fail(status, {
        step: 'age' as const,
        problem: given === null ? undefined : ageInvalid,
      });
    }
    return fail(status, {step: 'refused' as const, problem});
  },
} satisfies Actions;
