import {fail} from '@sveltejs/kit';
import type {GroupEvent} from '#lib/events.ts';
import {games} from '#lib/games.ts';
import {savingPage} from '#lib/server/account.ts';
import {vendors} from '#lib/server/market.ts';
import {formatsOf} from '#lib/server/pages.ts';
import {release} from '#lib/server/release.ts';
import {act, ask, every, type GroupView} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/**
 * The account, the formats each game's lists can be checked against, the
 * market release a list is priced from and its vendors' names, the groups a
 * list can be shared with, and the events of the account's groups still open
 * for a list to be submitted.
 */
export async function load(event: PageServerLoadEvent) {
  const [saving, held, groups, catalog, market, sellers, ...formats] =
    await Promise.all([
      savingPage(event),
      every<GroupEvent>(event, '', 'events'),
      ask<GroupView[]>(event, '/playgroups', {area: 'social'}),
      release('catalog'),
      release('market'),
      vendors(),
      ...Object.keys(games).map(formatsOf),
    ]);
  return {
    ...saving,
    events:
      'data' in held ? held.data.filter(each => each.state === 'open') : [],
    groups:
      'data' in groups
        ? groups.data.map(({group_id, name}) => ({group_id, name}))
        : [],
    catalog: catalog?.version,
    market: market?.version,
    vendors: Object.fromEntries(sellers),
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

/** The list a form names, as the service's path takes it. */
async function listIn(request: Request) {
  const list = (await request.formData()).get('list');
  return typeof list === 'string' && list ? encodeURIComponent(list) : '';
}

const unnamed = {code: 'request.field_malformed', params: {field: 'list'}};

export const actions = {
  /**
   * Makes a secret link to one of the account's lists. The service shows the
   * link's token only now, so the page shows it once.
   */
  link: async event => {
    const list = await listIn(event.request);
    if (!list) {
      return fail(422, {problem: unnamed});
    }
    const {refused, data} = await act<{token: string}>(
      event,
      `/own/${list}/links`,
      {method: 'POST', area: 'lists'},
    );
    return refused ?? {token: data!.token};
  },

  /** Stops every link to one of the account's lists from working. */
  unlink: async event => {
    const list = await listIn(event.request);
    if (!list) {
      return fail(422, {problem: unnamed});
    }
    const {refused} = await act(event, `/own/${list}/links`, {
      method: 'DELETE',
      area: 'lists',
    });
    return refused ?? {unlinked: true};
  },
} satisfies Actions;
