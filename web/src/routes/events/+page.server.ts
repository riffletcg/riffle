import type {GroupEvent} from '#lib/events.ts';
import {games, type Game} from '#lib/games.ts';
import {signedInAs} from '#lib/server/account.ts';
import {
  act,
  answered,
  ask,
  every,
  type GroupView,
} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';
import {planOf} from './read.server.ts';

/** Reads the events of the reader's groups, soonest first, and the groups they can hold one for. */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const [events, groups] = await Promise.all([
    every<GroupEvent>(event, '', 'events'),
    ask<GroupView[]>(event, '/playgroups', {area: 'social'}),
  ]);
  return {
    me: me.user_id,
    events: answered(events),
    groups: answered(groups).map(({group_id, name}) => ({group_id, name})),
    games: Object.keys(games) as Game[],
  };
}

export const actions = {
  /** Holds an event for one of the reader's groups, and gives the page its id. */
  hold: async event => {
    const form = await event.request.formData();
    const field = (name: string) => String(form.get(name) ?? '');
    // The form's time has no zone of its own, and the page says it is UTC.
    const starts = new Date(`${field('starts')}Z`);
    const {refused, data} = await act<GroupEvent>(event, '', {
      method: 'POST',
      area: 'events',
      body: {
        group_id: field('group'),
        game_id: field('game'),
        format: field('format'),
        kind: field('kind'),
        name: field('name'),
        starts_at: Number.isNaN(starts.getTime()) ? '' : starts.toISOString(),
        ...planOf(form),
      },
    });
    return refused ?? {held: data.event_id};
  },
} satisfies Actions;
