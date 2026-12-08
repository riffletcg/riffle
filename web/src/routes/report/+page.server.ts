import {signedInAs} from '#lib/server/account.ts';
import {act} from '#lib/server/service.ts';
import {isId, targetOf} from './moderated.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/**
 * Reads what the page reports and who wrote it, as the Report link beside it
 * names them, and whether the reader is signed in to report it.
 */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  const author = event.url.searchParams.get('author');
  return {
    me: me?.user_id,
    target: targetOf(event.url.searchParams),
    // No one is offered a block of themselves.
    author: isId(author) && author !== me?.user_id ? author : undefined,
  };
}

export const actions = {
  /** Reports the thing for a reason the reader chose. */
  report: async event => {
    const form = await event.request.formData();
    const {refused} = await act(event, '/reports', {
      method: 'POST',
      area: 'moderation',
      body: {
        kind: String(form.get('kind') ?? ''),
        target_id: String(form.get('id') ?? ''),
        reason: String(form.get('reason') ?? ''),
      },
    });
    return refused ?? {reported: true};
  },

  /** Blocks the thing's author, so that nothing they write is shown to the reader. */
  block: async event => {
    const form = await event.request.formData();
    const author = encodeURIComponent(String(form.get('author') ?? ''));
    const {refused} = await act(event, `/blocks/${author}`, {
      method: 'PUT',
      area: 'moderation',
    });
    return refused ?? {blocked: true};
  },
} satisfies Actions;
