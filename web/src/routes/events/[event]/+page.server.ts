import {error, fail} from '@sveltejs/kit';
import {
  appointable,
  type GroupEvent,
  type Judge,
  type JudgeCall,
  type RecommendedPlan,
  type Registration,
  type StandingsView,
} from '#lib/events.ts';
import {loadCore} from '#lib/server/core.ts';
import {signedInAs} from '#lib/server/account.ts';
import {
  blockedBy,
  namesOf,
  reactionsTo,
  socialActions,
} from '#lib/server/people.ts';
import {
  act,
  answered,
  ask,
  every,
  type Answer,
  type Caller,
  type GroupView,
} from '#lib/server/service.ts';
import {drawnShare, planOf, rounds} from '../read.server.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** What an event is to the service when it is liked, commented on, or reported. */
const eventKind = 'events.event';

const unpaired = (answer: Answer<unknown>) =>
  'problem' in answer && answer.status === 404;

/**
 * Reads an event of one of the reader's groups: its rounds and standings once
 * it runs; its likes and the comments on it; for its organiser, the members
 * who could judge it, and, while it has no plan, the plan its game's rules
 * recommend; for the organiser and its judges, who registered, the lists
 * they submitted, its judges, and the judge calls; and the names of everyone
 * the page shows.
 */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const path = `/${encodeURIComponent(event.params.event)}`;
  const read = await ask<GroupEvent>(event, path, {area: 'events'});
  if ('problem' in read && read.status === 404) {
    error(404);
  }
  const held = answered(read);
  const organiser = held.organiser_id === me.user_id;
  const begun = held.state !== 'open';
  const ongoing = held.state !== 'done';
  const blocked = await blockedBy(event);
  const unplanned = !held.swiss_rounds && !held.top_cut;
  // Only the organiser and the event's judges may read its judges; anyone else is refused.
  const [judges, paired, standings, group, recommended, reactions] =
    await Promise.all([
      ask<Judge[]>(event, `${path}/judges`, {area: 'events'}),
      begun ? rounds(event, path) : [],
      begun
        ? ask<StandingsView>(event, `${path}/standings`, {area: 'events'})
        : undefined,
      organiser && ongoing
        ? ask<GroupView>(
            event,
            `/playgroups/${encodeURIComponent(held.group_id)}`,
            {area: 'social'},
          )
        : undefined,
      organiser && ongoing && unplanned
        ? ask<RecommendedPlan>(event, `${path}/plan/recommended`, {
            area: 'events',
          })
        : undefined,
      reactionsTo(
        event,
        eventKind,
        held.event_id,
        blocked,
        event.url.searchParams.get('comments'),
      ),
    ]);
  const judging = 'data' in judges;
  const [registrations, calls] = judging
    ? await Promise.all([
        every<Registration>(event, `${path}/registrations`, 'events'),
        begun
          ? every<JudgeCall>(event, `${path}/judge-calls`, 'events')
          : {data: []},
      ])
    : [];
  const appointing =
    judging && group && 'data' in group
      ? appointable(
          (group.data.members ?? []).map(member => member.user_id),
          judges.data,
          held.organiser_id,
        )
      : [];
  // The service finds no standings until the first round is paired.
  const ranked =
    standings && !unpaired(standings)
      ? answered(standings)
      : {standings: [], problems: []};
  const shown = {
    judges: judging ? judges.data : [],
    registrations: registrations && answered(registrations),
    rounds: paired,
    standings: ranked.standings,
    standingsProblems: ranked.problems,
    calls: calls ? answered(calls) : [],
    appointable: appointing,
  };
  const names = await namesOf(event, [
    held.organiser_id,
    ...shown.judges.map(judge => judge.user_id),
    ...shown.appointable,
    ...(shown.registrations ?? []).map(entry => entry.user_id),
    ...shown.rounds.flat().flatMap(table => [table.first_id, table.second_id]),
    ...shown.standings.map(standing => standing.user_id),
    ...shown.calls.flatMap(call => [call.caller_id, call.resolved_by]),
    ...reactions.comments.map(comment => comment.author_id),
  ]);
  return {
    me: me.user_id,
    event: held,
    organiser,
    judging,
    names,
    // A plan the rules give no rounds for, such as an unknown game's, is no recommendation.
    recommended:
      recommended && 'data' in recommended && recommended.data.swiss_rounds
        ? recommended.data
        : undefined,
    // The cut odds take the share of matches the game's results show drawn,
    // and the scoring of the game's tournament rules.
    drawn: held.state === 'running' ? await drawnShare(held.game_id) : 0,
    scoring:
      held.state === 'running'
        ? (await loadCore()).scoring(held.game_id).scoring
        : undefined,
    ...shown,
    ...reactions,
  };
}

/** Asks the service to change the event as a form says, and gives the reason if it does not. */
async function change(
  caller: Caller & {params: {event: string}},
  step: string,
  method: string,
  body?: unknown,
) {
  const path = `/${encodeURIComponent(caller.params.event)}${step}`;
  const {refused} = await act(caller, path, {method, area: 'events', body});
  return refused;
}

/** A whole number a form gives, or none. */
const count = (form: FormData, name: string) => Number(form.get(name) ?? NaN);

/** The member a form names, as the service's path takes it. */
const member = (form: FormData) =>
  encodeURIComponent(String(form.get('member') ?? ''));

export const actions = {
  ...socialActions,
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

  /**
   * Enters a player who has no account, under the name and with the list
   * they handed the organiser, while the event is open.
   */
  enter: async event => {
    const form = await event.request.formData();
    return change(event, '/registrations', 'POST', {
      player_name: String(form.get('name') ?? '').trim(),
      text: String(form.get('text') ?? ''),
    });
  },

  /** Takes back the entry of a player the organiser entered, while the event is open. */
  unenter: async event => {
    const form = await event.request.formData();
    const player = encodeURIComponent(String(form.get('player') ?? ''));
    return change(event, `/entries/${player}`, 'DELETE');
  },

  /** Records how the organiser or a judge resolved a judge call. */
  resolve: async event => {
    const form = await event.request.formData();
    const call = encodeURIComponent(String(form.get('call') ?? ''));
    return change(event, `/judge-calls/${call}`, 'PUT', {
      resolution: String(form.get('resolution') ?? ''),
    });
  },

  /** Calls a judge to the reader's table; the organiser and the judges are told. */
  callJudge: async event => {
    const form = await event.request.formData();
    return (
      (await change(event, '/judge-calls', 'POST', {
        round: count(form, 'round'),
        table_no: count(form, 'table'),
      })) ?? {called: count(form, 'table')}
    );
  },

  /** Plans the event's Swiss rounds and its top cut, or leaves either unsaid. */
  plan: async event =>
    change(event, '/plan', 'PUT', planOf(await event.request.formData())),

  /** Appoints a member of the event's group to judge it. */
  appoint: async event => {
    const form = await event.request.formData();
    return change(event, `/judges/${member(form)}`, 'PUT');
  },

  /** Stops a judge judging the event. */
  dismiss: async event => {
    const form = await event.request.formData();
    return change(event, `/judges/${member(form)}`, 'DELETE');
  },
} satisfies Actions;
