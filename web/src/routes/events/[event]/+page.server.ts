import {error, fail} from '@sveltejs/kit';
import type {
  GroupEvent,
  JudgeCall,
  Registration,
  RoundTable,
  Standing,
} from '#lib/events.ts';
import {signedInAs} from '#lib/server/account.ts';
import {namesOf} from '#lib/server/people.ts';
import {act, answered, ask, type Caller} from '#lib/server/service.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** Every round paired so far, the first first: the service reads one round at a time. */
async function rounds(caller: Caller, path: string) {
  const paired: RoundTable[][] = [];
  for (;;) {
    const round = await ask<RoundTable[]>(
      caller,
      `${path}/rounds/${paired.length + 1}`,
      {area: 'events'},
    );
    if ('problem' in round) {
      return paired;
    }
    paired.push(round.data);
  }
}

/**
 * Reads an event of one of the reader's groups: its rounds and standings once
 * it runs; for its organiser, who registered, the lists they submitted, and
 * the judges called; and the names of everyone the page shows.
 */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const path = `/events/${encodeURIComponent(event.params.event)}`;
  const read = await ask<GroupEvent>(event, path, {area: 'events'});
  if ('problem' in read && read.status === 404) {
    error(404);
  }
  const held = answered(read);
  const organiser = held.organiser_id === me.user_id;
  const begun = held.state !== 'open';
  const [registrations, paired, standings, calls] = await Promise.all([
    organiser
      ? ask<Registration[]>(event, `${path}/registrations`, {area: 'events'})
      : undefined,
    begun ? rounds(event, path) : [],
    begun
      ? ask<Standing[]>(event, `${path}/standings`, {area: 'events'})
      : undefined,
    organiser && begun
      ? ask<JudgeCall[]>(event, `${path}/judge-calls`, {area: 'events'})
      : undefined,
  ]);
  const shown = {
    registrations: registrations && answered(registrations),
    rounds: paired,
    standings: standings ? answered(standings) : [],
    calls: calls ? answered(calls) : [],
  };
  const names = await namesOf(event, [
    held.organiser_id,
    ...(shown.registrations ?? []).map(entry => entry.user_id),
    ...shown.rounds.flat().flatMap(table => [table.first_id, table.second_id]),
    ...shown.standings.map(standing => standing.user_id),
    ...shown.calls.map(call => call.caller_id),
  ]);
  return {me: me.user_id, event: held, organiser, names, ...shown};
}

/** Asks the service to change the event as a form says, and gives the reason if it does not. */
async function change(
  caller: Caller & {params: {event: string}},
  step: string,
  method: string,
  body?: unknown,
) {
  const path = `/events/${encodeURIComponent(caller.params.event)}${step}`;
  const {refused} = await act(caller, path, {method, area: 'events', body});
  return refused;
}

/** A whole number a form gives, or none. */
const count = (form: FormData, name: string) => Number(form.get(name) ?? NaN);

export const actions = {
  register: event => change(event, '/registration', 'PUT'),
  withdraw: event => change(event, '/registration', 'DELETE'),
  start: event => change(event, '/start', 'POST'),
  pair: event => change(event, '/rounds', 'POST'),
  finish: event => change(event, '/finish', 'POST'),

  /**
   * Shares one saved version of the reader's list with the event, as the list
   * editor sends it, once the reader has ticked the box that says so.
   */
  submit: async event => {
    const form = await event.request.formData();
    if (form.get('share') !== 'yes') {
      return fail(422, {problem: {code: 'site.share_unchosen', params: {}}});
    }
    return change(event, '/registration/list', 'PUT', {
      list_id: String(form.get('list') ?? ''),
      version_id: String(form.get('version') ?? ''),
      text: String(form.get('text') ?? ''),
    });
  },

  /** Records the games each player won at a table, and the games drawn. */
  report: async event => {
    const form = await event.request.formData();
    const table = `/rounds/${count(form, 'round')}/tables/${count(form, 'table')}/result`;
    return change(event, table, 'PUT', {
      first_wins: count(form, 'first'),
      second_wins: count(form, 'second'),
      draws: count(form, 'draws'),
    });
  },

  /** Records how the organiser resolved a judge call. */
  resolve: async event => {
    const form = await event.request.formData();
    const call = encodeURIComponent(String(form.get('call') ?? ''));
    return change(event, `/judge-calls/${call}`, 'PUT', {
      resolution: String(form.get('resolution') ?? ''),
    });
  },

  /** Calls a judge to the reader's table; the organiser is told. */
  callJudge: async event => {
    const form = await event.request.formData();
    return (
      (await change(event, '/judge-calls', 'POST', {
        round: count(form, 'round'),
        table_no: count(form, 'table'),
      })) ?? {called: count(form, 'table')}
    );
  },
} satisfies Actions;
