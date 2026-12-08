import type {Shared} from '#lib/components/social/lists.ts';
import {isGame} from '#lib/games.ts';
import {namedIn, type Names, type PublicHit} from '#lib/people.ts';
import {savingPage} from '#lib/server/account.ts';
import {
  blockedBy,
  namesOf,
  query,
  readLists,
  shownRefusal,
} from '#lib/server/people.ts';
import {ask, type Page} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

// The most lists a page shows. Each is read with its lines, so the reader's
// device can compare it with their collection.
const pageSize = '20';

/**
 * The names of the people a search found and of the owners of the lists it
 * found, as the search gives them: a profile by its handle and name, a list's
 * owner by the handle of their public profile.
 */
function namesIn(hits: PublicHit[]): Names {
  const names: Names = {};
  for (const hit of hits) {
    if (hit.kind === 'social.profile') {
      names[hit.user_id] = {user_id: hit.user_id, ...namedIn(hit.title)};
    } else if (hit.handle) {
      names[hit.user_id] ??= {
        user_id: hit.user_id,
        handle: hit.handle,
        display_name: '',
      };
    }
  }
  return names;
}

/** Reads a page of what a search of public things found, or of the newest public lists. */
async function found(event: PageServerLoadEvent, blocked: Set<string>) {
  const asked = event.url.searchParams;
  const words = asked.get('q')?.trim();
  const page_token = asked.get('page');
  if (words) {
    const answer = await ask<Page<PublicHit>>(
      event,
      `/public${query({q: words, page_size: pageSize, page_token})}`,
      {area: 'search'},
    );
    if (!('data' in answer)) {
      return {problem: answer.problem};
    }
    const hits = answer.data.items.filter(hit => !blocked.has(hit.user_id));
    return {
      people: hits
        .filter(hit => hit.kind === 'social.profile')
        .map(hit => ({user_id: hit.user_id})),
      names: namesIn(hits),
      lists: await readLists(
        event,
        hits.flatMap(hit =>
          hit.kind === 'lists.list' && hit.row_id
            ? [{space: hit.user_id, list: hit.row_id}]
            : [],
        ),
        blocked,
      ),
      next: answer.data.next_page_token ?? undefined,
    };
  }
  const game = asked.get('game');
  const answer = await ask<Page<Shared>>(
    event,
    `/public${query({game: game && isGame(game) ? game : undefined, page_size: pageSize, page_token})}`,
    {area: 'lists'},
  );
  if (!('data' in answer)) {
    return {problem: shownRefusal(answer)};
  }
  const lists = await readLists(
    event,
    answer.data.items.map(list => ({
      space: list.space_id,
      list: list.list_id,
    })),
    blocked,
  );
  return {
    people: [],
    names: await namesOf(
      event,
      lists.map(list => list.space_id),
    ),
    lists,
    next: answer.data.next_page_token ?? undefined,
  };
}

/**
 * Reads what people made public: what a search of it found, or the newest
 * public lists of a game, each list with its lines, leaving out anyone the
 * reader blocked.
 */
export async function load(event: PageServerLoadEvent) {
  const [saving, blocked] = await Promise.all([
    savingPage(event),
    blockedBy(event),
  ]);
  const shown = await found(event, blocked);
  return {
    ...saving,
    words: event.url.searchParams.get('q')?.trim() ?? '',
    game: event.url.searchParams.get('game') ?? '',
    people: shown.people ?? [],
    lists: shown.lists ?? [],
    next: shown.next,
    problem: shown.problem,
    names: shown.names ?? {},
  };
}
