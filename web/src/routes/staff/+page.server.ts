import {namesOf} from '#lib/server/people.ts';
import {act, type Page} from '#lib/server/service.ts';
import {
  pageQuery,
  type QueueEntry,
  type TakedownView,
} from '../report/moderated.ts';
import {staffRead} from './staff.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/**
 * Reads the held texts and the copyright notices that wait for a decision,
 * oldest first, with the names of their authors.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const asked = event.url.searchParams;
  const [queue, notices] = await Promise.all([
    staffRead<Page<QueueEntry>>(
      event,
      `/staff/queue${pageQuery(asked.get('queue'))}`,
    ),
    staffRead<Page<TakedownView>>(
      event,
      `/staff/takedowns${pageQuery(asked.get('notices'))}`,
    ),
  ]);
  if (!queue || !notices) {
    return {passkey: true as const};
  }
  return {
    queue: queue.items,
    queueNext: queue.next_page_token ?? undefined,
    notices: notices.items,
    noticesNext: notices.next_page_token ?? undefined,
    names: await namesOf(event, [
      ...queue.items.map(entry => entry.author_id),
      ...notices.items.map(notice => notice.author_id),
    ]),
  };
}

export const actions = {
  /** Shows a held text again, or removes it. */
  decide: async event => {
    const form = await event.request.formData();
    const entry = encodeURIComponent(String(form.get('entry') ?? ''));
    const decision = String(form.get('decision') ?? '');
    const {refused} = await act(event, `/staff/queue/${entry}/decide`, {
      method: 'POST',
      area: 'moderation',
      body: {decision},
    });
    return refused ?? {decided: decision};
  },

  /**
   * Upholds a copyright notice, which keeps what it names hidden and counts
   * against its author, or rejects it and shows that again.
   */
  decideNotice: async event => {
    const form = await event.request.formData();
    const notice = encodeURIComponent(String(form.get('notice') ?? ''));
    const upheld = form.get('upheld') === 'yes';
    const {refused} = await act(event, `/staff/takedowns/${notice}/decide`, {
      method: 'POST',
      area: 'moderation',
      body: {upheld},
    });
    return refused ?? {upheld};
  },

  /**
   * Marks a countered notice's claimant as gone to court, which keeps what it
   * names hidden, or a counter-notice as sent on to its claimant by hand.
   */
  markNotice: async event => {
    const form = await event.request.formData();
    const notice = encodeURIComponent(String(form.get('notice') ?? ''));
    const mark =
      form.get('mark') === 'court-action' ? 'court-action' : 'forwarded';
    const {refused} = await act(event, `/staff/takedowns/${notice}/${mark}`, {
      method: 'POST',
      area: 'moderation',
    });
    return refused ?? {marked: mark};
  },
} satisfies Actions;
