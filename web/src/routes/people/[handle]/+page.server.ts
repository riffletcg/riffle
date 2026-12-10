import {error} from '@sveltejs/kit';
import type {Shared} from '#lib/components/social/lists.ts';
import {listedAsChosen} from '#lib/headers.ts';
import type {Profile} from '#lib/people.ts';
import {savingPage} from '#lib/server/account.ts';
import {
  blockedBy,
  follows,
  namesOf,
  query,
  reactionsTo,
  readLists,
  shownRefusal,
  socialActions,
} from '#lib/server/people.ts';
import {act, ask, type Page} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** What a profile is to the service when it is liked, commented on, or reported. */
const profileKind = 'social.profile';

/**
 * Reads a person's profile as the reader may see it, with its likes, the
 * comments on it, the person's public lists, and whether the reader follows
 * them. A handle no one has, or whose profile the reader may not see, is not
 * found, as is the profile of someone the reader blocked.
 */
export async function load(event: PageServerLoadEvent) {
  const [saving, found, blocked] = await Promise.all([
    savingPage(event),
    ask<Profile>(
      event,
      `/profiles/${encodeURIComponent(event.params.handle)}`,
      {
        area: 'social',
      },
    ),
    blockedBy(event),
  ]);
  if ('problem' in found) {
    const problem = shownRefusal(found);
    if (!problem) {
      error(404);
    }
    return {...saving, problem, profile: undefined};
  }
  const profile = found.data;
  const me = saving.account?.user_id;
  const [reactions, lists, followed] = await Promise.all([
    reactionsTo(
      event,
      profileKind,
      profile.user_id,
      blocked,
      event.url.searchParams.get('comments'),
    ),
    ask<Page<Shared>>(
      event,
      `/public${query({owner: profile.user_id, page_size: '100'})}`,
      {area: 'lists'},
    ),
    me && me !== profile.user_id
      ? follows(event, profile.user_id)
      : Promise.resolve(false),
  ]);
  return {
    ...saving,
    problem: undefined,
    profile,
    indexed: listedAsChosen(event.locals, profile.search_indexing),
    ...reactions,
    lists: await readLists(
      event,
      'data' in lists
        ? lists.data.items.map(list => ({
            space: list.space_id,
            list: list.list_id,
          }))
        : [],
      blocked,
    ),
    listsRefused: 'problem' in lists ? shownRefusal(lists) : undefined,
    followed,
    names: await namesOf(event, [
      profile.user_id,
      ...reactions.comments.map(each => each.author_id),
    ]),
  };
}

export const actions = {
  ...socialActions,

  /** Follows the person, who is told. */
  follow: async event => {
    const user = String((await event.request.formData()).get('user') ?? '');
    const {refused} = await act(event, `/follows/${encodeURIComponent(user)}`, {
      method: 'PUT',
      area: 'social',
    });
    return refused ?? {followed: true};
  },

  /** Stops following the person. */
  unfollow: async event => {
    const user = String((await event.request.formData()).get('user') ?? '');
    const {refused} = await act(event, `/follows/${encodeURIComponent(user)}`, {
      method: 'DELETE',
      area: 'social',
    });
    return refused ?? {unfollowed: true};
  },
} satisfies Actions;
