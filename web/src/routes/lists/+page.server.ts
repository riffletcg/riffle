import type {GroupEvent} from '#lib/events.ts';
import {games} from '#lib/games.ts';
import {savingPage} from '#lib/server/account.ts';
import {formatsOf} from '#lib/server/pages.ts';
import {release} from '#lib/server/release.ts';
import {ask} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * The account, the formats each game's lists can be checked against, and the
 * events of the account's groups still open for a list to be submitted.
 */
export async function load(event: PageServerLoadEvent) {
  const [saving, held, catalog, ...formats] = await Promise.all([
    savingPage(event),
    ask<GroupEvent[]>(event, '/events', {area: 'events'}),
    release('catalog'),
    ...Object.keys(games).map(formatsOf),
  ]);
  return {
    ...saving,
    events:
      'data' in held ? held.data.filter(each => each.state === 'open') : [],
    catalog: catalog?.version,
    formats: Object.fromEntries(
      Object.keys(games).map((game, at) => [
        game,
        [...formats[at]]
          .map(([id, name]) => ({id, name}))
          .sort((a, b) => a.name.localeCompare(b.name)),
      ]),
    ),
  };
}
