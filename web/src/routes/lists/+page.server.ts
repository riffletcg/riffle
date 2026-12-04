import type {GroupEvent} from '#lib/events.ts';
import {games} from '#lib/games.ts';
import {savingPage} from '#lib/server/account.ts';
import {listFiles} from '#lib/server/release.ts';
import {ask} from '#lib/server/service.ts';
import type {PageServerLoadEvent} from './$types';

/**
 * The account, the formats each game's lists can be checked against, and the
 * events of the account's groups still open for a list to be submitted.
 */
export async function load(event: PageServerLoadEvent) {
  const [saving, held, ...listed] = await Promise.all([
    savingPage(event),
    ask<GroupEvent[]>(event, '/events', {area: 'events'}),
    ...Object.keys(games).map(game => listFiles('catalog', `formats/${game}/`)),
  ]);
  return {
    ...saving,
    events:
      'data' in held ? held.data.filter(each => each.state === 'open') : [],
    catalog: listed[0].release?.version,
    formats: Object.fromEntries(
      Object.keys(games).map((game, at) => [
        game,
        listed[at].files.map(file =>
          file.slice(`formats/${game}/`.length, -'.json'.length),
        ),
      ]),
    ),
  };
}
