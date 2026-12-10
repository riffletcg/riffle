/**
 * The service's profiles, groups, events, and trades, for the browser tests,
 * answered as the service answers them: a name is given only from a profile
 * that is public or the reader's own, and not of anyone the reader blocked; a
 * group's events are its members' alone, and each reader sees their own
 * registration; events, registrations, judge calls, and trades are read a
 * page at a time; an event's changes stream to those who may see them, from
 * the last one a reader heard; registration is open until an event starts; a
 * list is submitted by sharing one version's text, since the site has no list
 * the service can read; the organiser enters a player who has no account,
 * with the list they handed in, and takes the entry back, while the event is
 * open; the organiser plans the Swiss rounds and the cut, and no round is
 * paired past the plan; the organiser appoints judges from the group, and
 * only the organiser and the judges read the registrations, see the judge
 * calls, and resolve them, each member's list a judge reads being logged for
 * that member; the organiser, the judges, and the players read the tables
 * and the standings, which the core pairs and ranks by the event's game's
 * tournament rules, as the service has it do, and a round is paired once the
 * last has every result, and never for a game whose rules the core does not
 * know; while an event has no plan, the organiser reads the plan its game's
 * rules recommend for the players registered; a player who erases their account
 * leaves an event that has not started, and stays in one that has as a
 * deleted player; and a trade is offered to someone in a group with the
 * proposer and answered once, by the side whose turn it is.
 */
import {randomUUID} from 'node:crypto';
import type {Problem} from 'riffle-core';
import {playedTable} from '#lib/events.ts';
import {core} from '../fixtures/core.ts';

/** A refusal, as a stable code with its values and the status it is sent with. */
export class Refused {
  readonly status: number;
  readonly code: string;
  readonly params: Record<string, unknown>;
  /** The problems behind the refusal, in the core's problem format, where there are any. */
  readonly errors?: Problem[];

  constructor(status: number, code: string, params = {}, errors?: Problem[]) {
    this.status = status;
    this.code = code;
    this.params = params;
    this.errors = errors;
  }
}

/** Sends one server-sent event: its name, its data, and its id when it has one. */
export type Send = (name: string, data: string, id?: string) => void;

const notFound = () => new Refused(404, 'request.not_found');
const now = () => new Date().toISOString();
const kinds = ['tournament', 'league', 'cube_night', 'pod'];

/**
 * One page of rows, as the service gives a list: as many as `page_size`
 * asks, from where `page_token` says, with a token for the next page when
 * there is one.
 */
function paged<T>(url: URL, rows: T[]) {
  const size = Number(url.searchParams.get('page_size') ?? 50);
  const from = Number(url.searchParams.get('page_token') ?? 0);
  const next = from + size;
  return {
    json: {
      items: rows.slice(from, next),
      next_page_token: next < rows.length ? String(next) : null,
    },
  };
}

interface Group {
  group_id: string;
  name: string;
  members: string[];
}

interface Entry {
  user_id: string;
  /** The name a player with no account was entered under. */
  player_name?: string;
  deleted?: boolean;
  registered_at: string;
  list_id?: string;
  list_version?: string;
  list_text?: string;
  list_shown_id?: string;
  submitted_at?: string;
  locked_at?: string;
}

interface Table {
  round: number;
  table_no: number;
  first_id: string;
  second_id: string | null;
  first_wins: number | null;
  second_wins: number | null;
  draws: number | null;
}

interface Held {
  event_id: string;
  organiser_id: string;
  group_id: string;
  game_id: string;
  format: string;
  kind: string;
  name: string;
  starts_at: string;
  swiss_rounds: number | null;
  top_cut: number | null;
  state: 'open' | 'running' | 'done';
  entries: Entry[];
  tables: Table[];
  calls: Call[];
  judges: Array<{user_id: string; appointed_at: string}>;
}

interface Call {
  call_id: string;
  caller_id: string;
  round: number;
  table_no: number;
  called_at: string;
  resolved_at: string | null;
  resolved_by: string | null;
  resolution: string | null;
}

/** A profile, as its owner wrote it. */
export interface Profile {
  handle: string;
  display_name: string;
  public: boolean;
}

interface Line {
  side: string;
  product_id?: string;
  qty?: number;
  cash_amount?: string;
  currency?: string;
}

interface Trade {
  trade_id: string;
  proposer_id: string;
  counterparty_id: string;
  state: string;
  note: string;
  moderation: string;
  offered_at: string;
  answered_at: string | null;
  lines: Line[];
}

/** What a request's body may hold, across these routes. */
type Sent = Record<string, unknown>;

/** Something that changed at an event, numbered, as its stream names it. */
interface Change {
  number: number;
  event_id: string;
  kind: 'event' | 'registration' | 'pairing' | 'result' | 'judge_call';
  place: {round?: number; table_no?: number};
}

/** Says who read a member's submitted list, and how, for the member's access log. */
export type ListRead = (player: string, judge: string, action: string) => void;

/** The lines of a list's text that name cards, as the service's check finds them. */
const cardLines = (text: string) =>
  text.split('\n').filter(line => line.trim() && !/^\s*(#|\/\/)/.test(line));

/** Reads an event's plan from a body, as the service checks it. */
function planOf(sent: Sent) {
  const [rounds, cut] = [sent.swiss_rounds, sent.top_cut].map(value =>
    value === undefined || value === null ? null : Number(value),
  );
  if (
    rounds !== null &&
    !(Number.isInteger(rounds) && rounds >= 1 && rounds <= 20)
  ) {
    throw new Refused(422, 'events.rounds_out_of_range');
  }
  if (cut !== null && !(Number.isInteger(cut) && cut >= 2 && cut <= 256)) {
    throw new Refused(422, 'events.cut_out_of_range');
  }
  return {swiss_rounds: rounds, top_cut: cut};
}

export class StandInGroups {
  readonly groups: Group[] = [];
  readonly events: Held[] = [];
  readonly trades: Trade[] = [];
  /** Each account's profile, by its id. */
  readonly profiles = new Map<string, Profile>();
  /** Whom each account has blocked, by its id. */
  readonly blocks = new Map<string, Set<string>>();
  /** Whether events' streams are open, as they are where the service has a channel. */
  streamsOn = true;
  private readonly changes: Change[] = [];
  private readonly following = new Set<(change: Change) => void>();

  /** @param listRead Called for each member's list a judge reads. */
  constructor(private readonly listRead: ListRead = () => {}) {}

  /**
   * Answers a route under `/v1/social`, `/v1/events`, or `/v1/trading` for a
   * signed-in user, who may name the last change of an event's stream they
   * heard.
   */
  answer(
    me: string,
    method: string,
    url: URL,
    sent: Sent,
    lastHeard?: string | string[],
  ) {
    const path = url.pathname;
    const route = `${method} ${path}`;
    if (route === 'GET /v1/social/names') {
      return {json: this.names(me, url.searchParams.get('ids') ?? '')};
    }
    if (route === 'GET /v1/social/playgroups') {
      return {
        json: this.mine(me).map(group => ({...group, members: undefined})),
      };
    }
    const [, group] =
      /^GET \/v1\/social\/playgroups\/([\w-]+)$/.exec(route) ?? [];
    if (group) {
      const found = this.mine(me).find(each => each.group_id === group);
      if (!found) {
        throw notFound();
      }
      const {members, ...rest} = found;
      return {
        json: {
          ...rest,
          members: members.map(user_id => ({user_id, role: 'member'})),
        },
      };
    }
    if (/^\/v1\/events(\/|$)/.test(path)) {
      return this.event(me, method, url, sent, Number(lastHeard ?? NaN));
    }
    if (path.startsWith('/v1/trading/trades')) {
      return this.trade(me, method, url, sent);
    }
    throw notFound();
  }

  /** The names a reader may see of the accounts asked for, as the service gives them. */
  private names(me: string, asked: string) {
    const ids = asked.split(',');
    if (ids.length > 100 || ids.some(id => !/^[\w-]{36}$/.test(id))) {
      throw new Refused(422, 'social.ids_malformed');
    }
    return ids.flatMap(user_id => {
      const profile = this.profiles.get(user_id);
      const seen =
        profile &&
        (profile.public || user_id === me) &&
        !this.blocks.get(me)?.has(user_id);
      return seen
        ? [
            {
              user_id,
              handle: profile.handle,
              display_name: profile.display_name,
            },
          ]
        : [];
    });
  }

  private mine(me: string) {
    return this.groups
      .map(group => ({
        ...group,
        owner_id: group.members[0],
        kind: 'playgroup',
        created_at: now(),
      }))
      .filter(group => group.members.includes(me));
  }

  private shares(a: string, b: string) {
    return this.groups.some(
      group => group.members.includes(a) && group.members.includes(b),
    );
  }

  private view(held: Held, me: string) {
    return {
      ...held,
      entries: undefined,
      tables: undefined,
      calls: undefined,
      judges: undefined,
      moderation: 'shown',
      registered: held.entries.length,
      registration: held.entries.find(each => each.user_id === me) ?? null,
    };
  }

  /** Says whether a reader is in the group that holds an event. */
  seesEvent(viewer: string | undefined, event: string) {
    const held = this.events.find(each => each.event_id === event);
    return Boolean(
      viewer &&
      held &&
      this.mine(viewer).some(group => group.group_id === held.group_id),
    );
  }

  /** Records a change to an event, and tells each stream following it. */
  private changed(
    held: Held,
    kind: Change['kind'],
    place: Change['place'] = {},
  ) {
    const change = {
      number: this.changes.length + 1,
      event_id: held.event_id,
      kind,
      place,
    };
    this.changes.push(change);
    for (const heard of this.following) {
      heard(change);
    }
  }

  /**
   * Follows an event's changes the reader may see, as the service's stream
   * does: `ready` first, with the change it follows on from, then what was
   * missed since the last change heard, if one was named, then each change as
   * it is made. Only the organiser and the judges hear of judge calls.
   */
  private follow(held: Held, me: string, lastHeard: number, send: Send) {
    const hears = (change: Change) =>
      change.event_id === held.event_id &&
      (change.kind !== 'judge_call' ||
        held.organiser_id === me ||
        held.judges.some(judge => judge.user_id === me));
    const tell = (change: Change) => {
      if (hears(change)) {
        send(change.kind, JSON.stringify(change.place), String(change.number));
      }
    };
    const since = Number.isInteger(lastHeard) ? lastHeard : this.changes.length;
    send('ready', '{}', String(since));
    this.changes.slice(since).forEach(tell);
    this.following.add(tell);
    return () => this.following.delete(tell);
  }

  private event(
    me: string,
    method: string,
    url: URL,
    sent: Sent,
    lastHeard: number,
  ) {
    const path = url.pathname.slice('/v1/events'.length);
    if (path === '') {
      if (method === 'GET') {
        const seen = this.events
          .filter(held => this.mine(me).some(g => g.group_id === held.group_id))
          .sort((a, b) => a.starts_at.localeCompare(b.starts_at));
        return paged(
          url,
          seen.map(held => this.view(held, me)),
        );
      }
      return this.hold(me, sent);
    }
    const [, id, rest = ''] = /^\/([\w-]+)(\/.*)?$/.exec(path) ?? [];
    const held = this.events.find(each => each.event_id === id);
    if (!held || !this.mine(me).some(g => g.group_id === held.group_id)) {
      throw notFound();
    }
    const organiser = held.organiser_id === me;
    const entry = held.entries.find(each => each.user_id === me);
    const open = () => {
      if (held.state !== 'open') {
        throw new Refused(409, 'events.registration_closed');
      }
    };
    const running = () => {
      if (held.state !== 'running') {
        throw new Refused(409, 'events.not_running');
      }
    };
    const organised = () => {
      if (!organiser) {
        throw new Refused(403, 'request.forbidden');
      }
    };
    const judge = held.judges.some(each => each.user_id === me);
    const judging = () => {
      if (!organiser && !judge) {
        throw new Refused(403, 'request.forbidden');
      }
    };
    // The tables are the organiser's, the judges', and the players' to read.
    const seesTables = organiser || judge || Boolean(entry);
    const route = `${method} ${rest}`;
    switch (route) {
      case 'GET ':
        return {json: this.view(held, me)};
      case 'GET /stream':
        if (!this.streamsOn) {
          throw new Refused(503, 'events.stream_unavailable');
        }
        return {stream: (send: Send) => this.follow(held, me, lastHeard, send)};
      case 'PUT /plan': {
        organised();
        const plan = planOf(sent);
        if (held.state === 'done') {
          throw new Refused(409, 'events.done');
        }
        const paired = held.tables.at(-1)?.round ?? 0;
        if (plan.swiss_rounds !== null && plan.swiss_rounds < paired) {
          throw new Refused(409, 'events.rounds_paired');
        }
        Object.assign(held, plan);
        this.changed(held, 'event');
        return {json: this.view(held, me)};
      }
      case 'PUT /registration':
        open();
        if (!entry) {
          held.entries.push({user_id: me, registered_at: now()});
          this.changed(held, 'registration');
        }
        return {status: 204};
      case 'DELETE /registration':
        open();
        held.entries = held.entries.filter(each => each.user_id !== me);
        this.changed(held, 'registration');
        return {status: 204};
      case 'PUT /registration/list': {
        if (sent.text === undefined) {
          // The site makes no list the service can read.
          throw new Refused(422, 'events.list_unreadable');
        }
        const text = String(sent.text);
        if (!sent.list_id || !sent.version_id || !cardLines(text).length) {
          throw new Refused(422, 'events.list_malformed');
        }
        if (!entry || entry.locked_at) {
          throw new Refused(409, 'events.registration_closed');
        }
        Object.assign(entry, {
          list_id: sent.list_id,
          list_version: sent.version_id,
          list_text: text,
          list_shown_id: randomUUID(),
          submitted_at: now(),
        });
        this.changed(held, 'registration');
        return {status: 204};
      }
      case 'GET /registrations': {
        judging();
        const page = paged(url, held.entries);
        if (!organiser) {
          for (const read of page.json.items) {
            if (read.list_text && !read.player_name && read.user_id !== me) {
              this.listRead(read.user_id, me, `GET ${url.pathname}`);
            }
          }
        }
        return page;
      }
      case 'POST /registrations': {
        organised();
        const name = String(sent.player_name ?? '').trim();
        if (!name || name.length > 100 || name.includes('\n')) {
          throw new Refused(422, 'request.field_malformed', {
            field: 'player_name',
          });
        }
        const text = String(sent.text ?? '');
        if (!cardLines(text).length) {
          throw new Refused(422, 'events.list_malformed');
        }
        open();
        const entered = {
          user_id: randomUUID(),
          player_name: name,
          deleted: false,
          registered_at: now(),
          list_text: text,
          list_shown_id: randomUUID(),
          submitted_at: now(),
        };
        held.entries.push(entered);
        this.changed(held, 'registration');
        return {status: 201, json: entered};
      }
      case 'POST /start':
        organised();
        if (held.state !== 'open' || held.entries.length < 2) {
          throw new Refused(409, 'events.cannot_start');
        }
        held.state = 'running';
        for (const each of held.entries) {
          each.locked_at = now();
        }
        this.changed(held, 'event');
        return {json: this.view(held, me)};
      case 'POST /finish':
        organised();
        running();
        held.state = 'done';
        this.changed(held, 'event');
        return {json: this.view(held, me)};
      case 'POST /rounds':
        organised();
        running();
        return {status: 201, json: this.pair(held)};
      case 'GET /standings': {
        const players = (seesTables ? held.entries : [])
          .map(each => each.user_id)
          .filter(player =>
            held.tables.some(table =>
              [table.first_id, table.second_id].includes(player),
            ),
          );
        if (!players.length) {
          throw notFound();
        }
        return {json: this.standings(held, players)};
      }
      case 'GET /plan/recommended': {
        organised();
        const players = Number(
          url.searchParams.get('players') ?? held.entries.length,
        );
        const plan = core.recommended_plan(
          held.game_id,
          players,
          url.searchParams.get('draft_playoff') === 'true',
        );
        return {
          json: {
            players,
            swiss_rounds: plan.rounds,
            top_cut: plan.cut ?? null,
            problems: plan.problems ?? [],
          },
        };
      }
      case 'GET /judges':
        judging();
        return {json: held.judges};
      case 'GET /judge-calls':
        judging();
        return paged(url, held.calls);
      case 'POST /judge-calls': {
        running();
        const call: Call = {
          call_id: randomUUID(),
          caller_id: me,
          round: Number(sent.round),
          table_no: Number(sent.table_no),
          called_at: now(),
          resolved_at: null,
          resolved_by: null,
          resolution: null,
        };
        held.calls.push(call);
        this.changed(held, 'judge_call', {
          round: call.round,
          table_no: call.table_no,
        });
        return {status: 201, json: call};
      }
    }
    const [, called] = /^PUT \/judge-calls\/([\w-]+)$/.exec(route) ?? [];
    if (called) {
      judging();
      const call = held.calls.find(each => each.call_id === called);
      if (!call) {
        throw notFound();
      }
      Object.assign(call, {
        resolved_at: now(),
        resolved_by: me,
        resolution: String(sent.resolution ?? '').trim(),
      });
      this.changed(held, 'judge_call', {
        round: call.round,
        table_no: call.table_no,
      });
      return {json: call};
    }
    const [, appointed] =
      /^(?:PUT|DELETE) \/judges\/([\w-]+)$/.exec(route) ?? [];
    if (appointed) {
      organised();
      const group = this.groups.find(each => each.group_id === held.group_id);
      const judge = held.judges.find(each => each.user_id === appointed);
      if (method === 'PUT' && group?.members.includes(appointed)) {
        if (!judge) {
          held.judges.push({user_id: appointed, appointed_at: now()});
        }
        return {status: 204};
      }
      if (method === 'DELETE' && judge) {
        held.judges = held.judges.filter(each => each !== judge);
        return {status: 204};
      }
      throw notFound();
    }
    const [, player] = /^DELETE \/entries\/([\w-]+)$/.exec(route) ?? [];
    if (player) {
      organised();
      open();
      const kept = held.entries.filter(
        each => !(each.user_id === player && each.player_name),
      );
      if (kept.length === held.entries.length) {
        throw notFound();
      }
      held.entries = kept;
      this.changed(held, 'registration');
      return {status: 204};
    }
    const [, round] = /^GET \/rounds\/(\d+)$/.exec(route) ?? [];
    if (round) {
      const tables = seesTables
        ? held.tables.filter(table => table.round === Number(round))
        : [];
      if (!tables.length) {
        throw notFound();
      }
      return {json: {tables, problems: []}};
    }
    const [, at, table] =
      /^PUT \/rounds\/(\d+)\/tables\/(\d+)\/result$/.exec(route) ?? [];
    if (at) {
      const found = held.tables.find(
        each => each.round === Number(at) && each.table_no === Number(table),
      );
      if (
        !found ||
        !(organiser || [found.first_id, found.second_id].includes(me))
      ) {
        throw notFound();
      }
      const counts = [sent.first_wins, sent.second_wins, sent.draws].map(
        Number,
      );
      if (counts.some(count => !Number.isInteger(count) || count < 0)) {
        throw new Refused(422, 'events.result_invalid');
      }
      running();
      [found.first_wins, found.second_wins, found.draws] = counts;
      this.changed(held, 'result', {
        round: found.round,
        table_no: found.table_no,
      });
      return {status: 204};
    }
    throw notFound();
  }

  /**
   * Takes an erased account out of every event: an event that has not
   * started loses its registration, and one that has keeps its place as a
   * deleted player, under an id of the event's own, without its list.
   */
  erased(user_id: string) {
    for (const held of this.events) {
      const entry = held.entries.find(each => each.user_id === user_id);
      if (entry && held.state === 'open') {
        held.entries = held.entries.filter(each => each !== entry);
      } else if (entry) {
        const deleted = randomUUID();
        Object.assign(entry, {user_id: deleted, deleted: true});
        for (const field of [
          'list_id',
          'list_version',
          'list_text',
          'list_shown_id',
        ] as const) {
          delete entry[field];
        }
        for (const table of held.tables) {
          table.first_id =
            table.first_id === user_id ? deleted : table.first_id;
          table.second_id =
            table.second_id === user_id ? deleted : table.second_id;
        }
      }
    }
  }

  /** Holds an event for one of a member's groups, with the member as its organiser. */
  hold(me: string, sent: Sent) {
    if (!kinds.includes(String(sent.kind))) {
      throw new Refused(422, 'events.kind_unknown');
    }
    const name = String(sent.name ?? '').trim();
    if (!name || name.length > 200) {
      throw new Refused(422, 'events.name_malformed');
    }
    const plan = planOf(sent);
    if (!this.mine(me).some(group => group.group_id === sent.group_id)) {
      throw notFound();
    }
    const held: Held = {
      event_id: randomUUID(),
      organiser_id: me,
      group_id: String(sent.group_id),
      game_id: String(sent.game_id),
      format: String(sent.format),
      kind: String(sent.kind),
      name,
      starts_at: String(sent.starts_at),
      ...plan,
      state: 'open',
      entries: [],
      tables: [],
      calls: [],
      judges: [],
    };
    this.events.push(held);
    return {status: 201, json: this.view(held, me)};
  }

  /** The event's game's scoring, its tables as the core reads them, and the seed its id gives, as the service passes them. */
  private scored(held: Held) {
    const tables = held.tables.map(playedTable);
    const seed = Number.parseInt(
      held.event_id.replaceAll('-', '').slice(0, 8),
      16,
    );
    return {...core.scoring(held.game_id), tables, seed};
  }

  /** Pairs the next round by the core's Swiss pairing under the event's game's rules. */
  private pair(held: Held) {
    if (
      held.tables.some(table => table.second_id && table.first_wins === null)
    ) {
      throw new Refused(409, 'events.round_unfinished');
    }
    const round = (held.tables.at(-1)?.round ?? 0) + 1;
    if (held.swiss_rounds !== null && round > held.swiss_rounds) {
      throw new Refused(409, 'events.rounds_planned_paired');
    }
    const {scoring, problems, tables: played, seed} = this.scored(held);
    if (!scoring) {
      throw new Refused(409, 'events.game_unscored', {}, problems);
    }
    const players = held.entries.map(each => each.user_id);
    const tables: Table[] = core
      .pair_round(players, played, scoring, seed)
      .tables.map((pairing, at) => ({
        round,
        table_no: at + 1,
        first_id: pairing.first,
        second_id: pairing.second ?? null,
        first_wins: null,
        second_wins: null,
        draws: null,
      }));
    held.tables.push(...tables);
    this.changed(held, 'pairing', {round});
    return {tables, problems: []};
  }

  /** The players given, ranked by the core under the event's game's rules, best first. */
  private standings(held: Held, players: string[]) {
    const {scoring, problems = [], tables, seed} = this.scored(held);
    if (!scoring) {
      return {standings: [], problems};
    }
    const ranked = core.standings(players, tables, scoring, seed);
    return {
      standings: ranked.standings.map(standing => {
        const entry = held.entries.find(
          each => each.user_id === standing.player,
        );
        return {
          user_id: standing.player,
          player_name: entry?.player_name ?? null,
          deleted: entry?.deleted ?? false,
          place: standing.place,
          points: standing.points,
          wins: standing.wins,
          losses: standing.losses,
          draws: standing.draws,
          tiebreakers: standing.tiebreakers,
        };
      }),
      problems: ranked.problems ?? [],
    };
  }

  private trade(me: string, method: string, url: URL, sent: Sent) {
    const path = url.pathname.slice('/v1/trading/trades'.length);
    if (path === '' && method === 'GET') {
      const seen = this.trades.filter(trade =>
        [trade.proposer_id, trade.counterparty_id].includes(me),
      );
      return paged(url, [...seen].reverse());
    }
    if (path === '' && method === 'POST') {
      return this.offer(me, sent);
    }
    const [, id] = /^\/([\w-]+)\/state$/.exec(path) ?? [];
    const trade = this.trades.find(each => each.trade_id === id);
    if (
      method !== 'PUT' ||
      !trade ||
      ![trade.proposer_id, trade.counterparty_id].includes(me)
    ) {
      throw notFound();
    }
    const allowed =
      me === trade.proposer_id ? ['withdrawn'] : ['accepted', 'declined'];
    if (!allowed.includes(String(sent.state))) {
      throw new Refused(422, 'trading.answer_unknown');
    }
    if (trade.state !== 'offered') {
      throw new Refused(409, 'trading.answered');
    }
    trade.state = String(sent.state);
    trade.answered_at = now();
    return {json: trade};
  }

  private offer(me: string, sent: Sent) {
    const lines = (Array.isArray(sent.lines) ? sent.lines : []) as Line[];
    const note = String(sent.note ?? '');
    if (!lines.length || lines.length > 200 || note.length > 500) {
      throw new Refused(422, 'trading.trade_malformed');
    }
    lines.forEach((line, at) => {
      const copies = Boolean(line.product_id) && Number(line.qty) > 0;
      const money =
        /^\d+(\.\d+)?$/.test(line.cash_amount ?? '') &&
        /^[A-Z]{3}$/.test(line.currency ?? '');
      if (
        !['proposer', 'counterparty'].includes(line.side) ||
        copies === money
      ) {
        throw new Refused(422, 'trading.line_malformed', {line: at});
      }
    });
    const counterparty = String(sent.counterparty_id);
    if (counterparty === me || !this.shares(me, counterparty)) {
      throw notFound();
    }
    const trade: Trade = {
      trade_id: randomUUID(),
      proposer_id: me,
      counterparty_id: counterparty,
      state: 'offered',
      note,
      moderation: 'shown',
      offered_at: now(),
      answered_at: null,
      lines,
    };
    this.trades.push(trade);
    return {status: 201, json: trade};
  }
}
