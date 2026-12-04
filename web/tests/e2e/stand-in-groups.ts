/**
 * The service's profiles, groups, events, and trades, for the browser tests,
 * answered as the service answers them: a name is given only from a profile
 * that is public or the reader's own, and not of anyone the reader blocked; a
 * group's events are its members' alone, and each reader sees their own
 * registration; registration is open until an event starts; a list is
 * submitted by sharing one version's text, since the site has no list the
 * service can read; only the organiser sees the judge calls; a round is
 * paired once the last has every result; and a trade is offered to someone
 * in a group with the proposer and answered once, by the side whose turn it
 * is.
 */
import {randomUUID} from 'node:crypto';

/** A refusal, as a stable code with its values and the status it is sent with. */
export class Refused {
  readonly status: number;
  readonly code: string;
  readonly params: Record<string, unknown>;

  constructor(status: number, code: string, params = {}) {
    this.status = status;
    this.code = code;
    this.params = params;
  }
}

const notFound = () => new Refused(404, 'request.not_found');
const now = () => new Date().toISOString();
const kinds = ['tournament', 'league', 'cube_night', 'pod'];

interface Group {
  group_id: string;
  name: string;
  members: string[];
}

interface Entry {
  user_id: string;
  registered_at: string;
  list_id?: string;
  list_version?: string;
  list_text?: string;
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
  state: 'open' | 'running' | 'done';
  entries: Entry[];
  tables: Table[];
  calls: Call[];
}

interface Call {
  call_id: string;
  caller_id: string;
  round: number;
  table_no: number;
  called_at: string;
  resolved_at: string | null;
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

export class StandInGroups {
  readonly groups: Group[] = [];
  readonly events: Held[] = [];
  readonly trades: Trade[] = [];
  /** Each account's profile, by its id. */
  readonly profiles = new Map<string, Profile>();
  /** Whom each account has blocked, by its id. */
  readonly blocks = new Map<string, Set<string>>();

  /** Answers a route under `/v1/social`, `/v1/events`, or `/v1/trading` for a signed-in user. */
  answer(me: string, method: string, url: URL, sent: Sent) {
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
    if (path.startsWith('/v1/events/events')) {
      return this.event(
        me,
        method,
        path.slice('/v1/events/events'.length),
        sent,
      );
    }
    if (path.startsWith('/v1/trading/trades')) {
      return this.trade(
        me,
        method,
        path.slice('/v1/trading/trades'.length),
        sent,
      );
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
      moderation: 'shown',
      registered: held.entries.length,
      registration: held.entries.find(each => each.user_id === me) ?? null,
    };
  }

  private event(me: string, method: string, path: string, sent: Sent) {
    if (path === '') {
      if (method === 'GET') {
        const seen = this.events.filter(held =>
          this.mine(me).some(g => g.group_id === held.group_id),
        );
        return {json: seen.map(held => this.view(held, me))};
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
    const route = `${method} ${rest}`;
    switch (route) {
      case 'GET ':
        return {json: this.view(held, me)};
      case 'PUT /registration':
        open();
        if (!entry) {
          held.entries.push({user_id: me, registered_at: now()});
        }
        return {status: 204};
      case 'DELETE /registration':
        open();
        held.entries = held.entries.filter(each => each.user_id !== me);
        return {status: 204};
      case 'PUT /registration/list': {
        if (sent.text === undefined) {
          // The site makes no list the service can read.
          throw new Refused(422, 'events.list_unreadable');
        }
        const text = String(sent.text);
        const lines = text
          .split('\n')
          .filter(line => line.trim() && !/^\s*(#|\/\/)/.test(line));
        if (!sent.list_id || !sent.version_id || !lines.length) {
          throw new Refused(422, 'events.list_malformed');
        }
        if (!entry || entry.locked_at) {
          throw new Refused(409, 'events.registration_closed');
        }
        Object.assign(entry, {
          list_id: sent.list_id,
          list_version: sent.version_id,
          list_text: text,
          submitted_at: now(),
        });
        return {status: 204};
      }
      case 'GET /registrations':
        organised();
        return {json: held.entries};
      case 'POST /start':
        organised();
        if (held.state !== 'open' || held.entries.length < 2) {
          throw new Refused(409, 'events.cannot_start');
        }
        held.state = 'running';
        for (const each of held.entries) {
          each.locked_at = now();
        }
        return {json: this.view(held, me)};
      case 'POST /finish':
        organised();
        running();
        held.state = 'done';
        return {json: this.view(held, me)};
      case 'POST /rounds':
        organised();
        running();
        return {status: 201, json: this.pair(held)};
      case 'GET /standings':
        return {json: this.standings(held)};
      case 'GET /judge-calls':
        organised();
        return {json: held.calls};
      case 'POST /judge-calls': {
        running();
        const call: Call = {
          call_id: randomUUID(),
          caller_id: me,
          round: Number(sent.round),
          table_no: Number(sent.table_no),
          called_at: now(),
          resolved_at: null,
          resolution: null,
        };
        held.calls.push(call);
        return {status: 201, json: call};
      }
    }
    const [, called] = /^PUT \/judge-calls\/([\w-]+)$/.exec(route) ?? [];
    if (called) {
      organised();
      const call = held.calls.find(each => each.call_id === called);
      if (!call) {
        throw notFound();
      }
      Object.assign(call, {
        resolved_at: now(),
        resolution: String(sent.resolution ?? '').trim(),
      });
      return {json: call};
    }
    const [, round] = /^GET \/rounds\/(\d+)$/.exec(route) ?? [];
    if (round) {
      const tables = held.tables.filter(table => table.round === Number(round));
      if (!tables.length) {
        throw notFound();
      }
      return {json: tables};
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
      return {status: 204};
    }
    throw notFound();
  }

  private hold(me: string, sent: Sent) {
    if (!kinds.includes(String(sent.kind))) {
      throw new Refused(422, 'events.kind_unknown');
    }
    const name = String(sent.name ?? '').trim();
    if (!name || name.length > 200) {
      throw new Refused(422, 'events.name_malformed');
    }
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
      state: 'open',
      entries: [],
      tables: [],
      calls: [],
    };
    this.events.push(held);
    return {status: 201, json: this.view(held, me)};
  }

  /** Pairs the next round by standing, the last player left with a bye. */
  private pair(held: Held) {
    if (
      held.tables.some(table => table.second_id && table.first_wins === null)
    ) {
      throw new Refused(409, 'events.round_unfinished');
    }
    const round = (held.tables.at(-1)?.round ?? 0) + 1;
    const players = this.standings(held).map(standing => standing.user_id);
    const tables: Table[] = [];
    for (let at = 0; at < players.length; at += 2) {
      tables.push({
        round,
        table_no: tables.length + 1,
        first_id: players[at],
        second_id: players[at + 1] ?? null,
        first_wins: null,
        second_wins: null,
        draws: null,
      });
    }
    held.tables.push(...tables);
    return tables;
  }

  /** Three points for a match won or a bye and one for a match drawn, best first. */
  private standings(held: Held) {
    const rows = held.entries.map(({user_id}) => {
      const row = {user_id, points: 0, wins: 0, losses: 0, draws: 0};
      for (const table of held.tables) {
        const seat = [table.first_id, table.second_id].indexOf(user_id);
        if (seat >= 0 && !table.second_id) {
          row.wins += 1;
        } else if (seat >= 0 && table.first_wins !== null) {
          const [own, other] =
            seat === 0
              ? [table.first_wins, table.second_wins!]
              : [table.second_wins!, table.first_wins];
          const kept = own > other ? 'wins' : own < other ? 'losses' : 'draws';
          row[kept] += 1;
        }
      }
      row.points = 3 * row.wins + row.draws;
      return row;
    });
    return rows.sort((a, b) => b.points - a.points);
  }

  private trade(me: string, method: string, path: string, sent: Sent) {
    if (path === '' && method === 'GET') {
      const seen = this.trades.filter(trade =>
        [trade.proposer_id, trade.counterparty_id].includes(me),
      );
      return {json: [...seen].reverse()};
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
