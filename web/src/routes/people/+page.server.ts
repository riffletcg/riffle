import type {Follow, Profile} from '#lib/people.ts';
import {savingPage} from '#lib/server/account.ts';
import {blockedBy, namesOf, query} from '#lib/server/people.ts';
import {act, ask, type Page} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/**
 * Reads the reader's own profile, if they made one, and a page each of the
 * people they follow and who follow them, leaving out anyone they blocked.
 */
export async function load(event: PageServerLoadEvent) {
  const saving = await savingPage(event);
  if (!saving.account) {
    const none = {people: [], next: undefined};
    return {
      ...saving,
      profile: undefined,
      following: none,
      followers: none,
      names: {},
    };
  }
  const asked = event.url.searchParams;
  const [own, following, followers, blocked] = await Promise.all([
    ask<Profile>(event, '/profile', {area: 'social'}),
    ask<Page<Follow>>(
      event,
      `/following${query({page_token: asked.get('following')})}`,
      {area: 'social'},
    ),
    ask<Page<Follow>>(
      event,
      `/followers${query({page_token: asked.get('followers')})}`,
      {area: 'social'},
    ),
    blockedBy(event),
  ]);
  const shown = (answer: typeof following) =>
    'data' in answer
      ? {
          people: answer.data.items.filter(each => !blocked.has(each.user_id)),
          next: answer.data.next_page_token ?? undefined,
        }
      : {people: [], next: undefined};
  const follows = {following: shown(following), followers: shown(followers)};
  return {
    ...saving,
    ...follows,
    profile: 'data' in own ? own.data : undefined,
    names: await namesOf(
      event,
      Object.values(follows).flatMap(({people}) =>
        people.map(each => each.user_id),
      ),
    ),
  };
}

export const actions = {
  /** Makes or replaces the reader's profile, whose words are checked before others see them. */
  save: async event => {
    const form = await event.request.formData();
    const field = (name: string) => String(form.get(name) ?? '');
    const {refused, data} = await act<Profile>(event, '/profile', {
      method: 'PUT',
      area: 'social',
      body: {
        handle: field('handle'),
        display_name: field('display_name'),
        bio: field('bio'),
        avatar: field('avatar'),
        public: form.get('public') === 'on',
        search_indexing: form.get('noindex') !== 'on',
      },
    });
    return refused ?? {saved: data!.state};
  },
} satisfies Actions;
