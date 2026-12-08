import {signedInAs} from '#lib/server/account.ts';
import {act, answered, ask, type Page} from '#lib/server/service.ts';
import {pageQuery} from '../report/moderated.ts';
import type {Notice, Subscription} from './notices.ts';
import type {Actions, PageServerLoadEvent, RequestEvent} from './$types';

/** How many notices a page of the list shows. */
const pageSize = '50';

/** Reads a page of the reader's notices, newest first, and the channels they asked for. */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const query = pageQuery(event.url.searchParams.get('page'), {
    page_size: pageSize,
  });
  const [notices, subscriptions] = await Promise.all([
    ask<Page<Notice>>(event, query, {area: 'notifications'}),
    ask<Subscription[]>(event, '/subscriptions', {area: 'notifications'}),
  ]);
  const listed = answered(notices);
  return {
    me: me.user_id,
    notices: listed.items,
    next: listed.next_page_token ?? undefined,
    subscriptions: answered(subscriptions),
  };
}

/** Marks notices read, by their places in the list, and hands back the first refusal. */
async function markRead(event: RequestEvent, ids: string[]) {
  const marked = await Promise.all(
    ids.map(id =>
      act(event, `/${encodeURIComponent(id)}/read`, {
        method: 'POST',
        area: 'notifications',
      }),
    ),
  );
  return marked.find(each => each.refused)?.refused;
}

export const actions = {
  /** Marks one notice read. */
  read: async event => {
    const form = await event.request.formData();
    return markRead(event, [String(form.get('notice') ?? '')]);
  },

  /** Marks read every unread notice the page showed. */
  readAll: async event => {
    const form = await event.request.formData();
    return markRead(event, form.getAll('notice').map(String));
  },

  /** Asks to be told of a kind of notice by email, by a webhook, or by push to this browser. */
  subscribe: async event => {
    const form = await event.request.formData();
    const channel = String(form.get('channel') ?? '');
    const endpoint = String(form.get('endpoint') ?? '').trim();
    const {refused, data} = await act<Subscription>(event, '/subscriptions', {
      method: 'POST',
      area: 'notifications',
      body: {
        kind: String(form.get('kind') ?? '*'),
        channel,
        endpoint: channel === 'email' ? null : endpoint,
      },
    });
    if (refused) {
      return refused;
    }
    return {subscribed: channel, secret: data.secret ?? undefined};
  },

  /** Stops a channel. */
  unsubscribe: async event => {
    const form = await event.request.formData();
    const id = encodeURIComponent(String(form.get('subscription') ?? ''));
    const {refused} = await act(event, `/subscriptions/${id}`, {
      method: 'DELETE',
      area: 'notifications',
    });
    return refused ?? {unsubscribed: true};
  },
} satisfies Actions;
