import {error} from '@sveltejs/kit';
import {namesOf} from '#lib/server/people.ts';
import {act, type Closure} from '#lib/server/service.ts';
import {isId} from '../../../report/moderated.ts';
import {staffRead} from '../../staff.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** What the service knows of an account, as staff read it. */
interface StaffAccount {
  user_id: string;
  created_at: string;
  trust_level: number;
  staff: boolean;
  deleted_at?: string | null;
}

/** Reads the account the address names, with its owner's name, for staff to close it. */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const {user} = event.params;
  if (!isId(user)) {
    error(404);
  }
  const account = await staffRead<StaffAccount>(
    event,
    `/staff/users/${user}`,
    'accounts',
  );
  if (!account) {
    return {passkey: true as const};
  }
  return {account, names: await namesOf(event, [account.user_id])};
}

export const actions = {
  /** Closes the account, whose owner is told the reason and may export their data for thirty days. */
  close: async event => {
    const reason = String((await event.request.formData()).get('reason') ?? '');
    const {refused, data} = await act<Closure>(
      event,
      `/staff/users/${encodeURIComponent(event.params.user)}/close`,
      {method: 'POST', body: {reason}},
    );
    return refused ?? {closed: data!.export_until};
  },
} satisfies Actions;
