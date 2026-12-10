/** Events a group holds, as the pages show them. */
import type {MatchRates, PlayedTable, Projection, Scoring} from 'riffle-core';
import type {MessageKey} from './i18n.ts';
import type {Place} from './people.ts';
import type {Problem} from './problems.ts';

/** The kinds of event a group can hold, each with its words. */
export const eventKinds: Record<string, MessageKey> = {
  tournament: 'events.kind.tournament',
  league: 'events.kind.league',
  cube_night: 'events.kind.cube_night',
  pod: 'events.kind.pod',
};

/** Where an event stands, in words. */
export const eventStates: Record<string, MessageKey> = {
  open: 'events.state.open',
  running: 'events.state.running',
  done: 'events.state.done',
};

/**
 * How often, in seconds, an event's page reads the event again while it is
 * open or running, where the service cannot stream the event's changes.
 */
export const refreshSeconds = 15;

/** An event a group holds, as its members see it. */
export interface GroupEvent {
  event_id: string;
  organiser_id: string;
  group_id: string;
  game_id: string;
  format: string;
  kind: string;
  name: string;
  starts_at: string;
  /** The Swiss rounds planned, when the organiser said. */
  swiss_rounds?: number | null;
  /** How many players make the top cut, when the organiser said. */
  top_cut?: number | null;
  state: 'open' | 'running' | 'done';
  moderation: string;
  registered: number;
  /** The reader's own registration, if they registered. */
  registration?: Registration | null;
}

/**
 * A player as an event's own rows name them: a member, by their account; a
 * player with no account, whom the organiser entered, by an id of the
 * event's own and the name moderation shows; or a deleted player, who erased
 * their account after the event started, by an id of the event's own.
 */
export interface Player {
  user_id: string;
  /** The name the organiser entered a player with no account under, once moderation shows it, and to the organiser at once. */
  player_name?: string | null;
  deleted?: boolean;
}

/**
 * Someone registered for an event, with the list they submitted, as the
 * organiser and the judges check it and as the person sees their own.
 */
export interface Registration extends Player {
  registered_at: string;
  list_id?: string | null;
  list_version?: string | null;
  /** The list's text, once it has passed moderation, or always for its player. */
  list_text?: string | null;
  list_moderation?: string | null;
  /** The id moderation knows the submitted list by, which a report names; given with its text. */
  list_shown_id?: string | null;
  submitted_at?: string | null;
  locked_at?: string | null;
}

/** One table of a round: two players, or one with a bye, and its result once recorded. */
export interface RoundTable {
  round: number;
  table_no: number;
  first_id?: string | null;
  second_id?: string | null;
  first_wins?: number | null;
  second_wins?: number | null;
  draws?: number | null;
}

/** A player's place in an event, by the points and tiebreakers of its game's tournament rules. */
export interface Standing extends Player {
  /** Their place, from 1; players level on points and every tiebreaker share one. */
  place: number;
  points: number;
  wins: number;
  losses: number;
  draws: number;
  /** Each of the game's tiebreakers for them, in the order the rules read them. */
  tiebreakers: number[];
}

/** An event's standings, and what kept them from being worked out by its game's rules. */
export interface StandingsView {
  standings: Standing[];
  problems: Problem[];
}

/** The Swiss rounds and top cut an event's game's tournament rules recommend for its players. */
export interface RecommendedPlan {
  players: number;
  swiss_rounds: number;
  top_cut?: number | null;
  problems: Problem[];
}

/** A judge called to a table, and how the organiser or a judge resolved it. */
export interface JudgeCall {
  call_id: string;
  caller_id: string;
  round: number;
  table_no: number;
  called_at: string;
  resolved_at?: string | null;
  resolved_by?: string | null;
  /** The ruling, once it has passed moderation, or always for the judge who wrote it. */
  resolution?: string | null;
}

/** Someone the organiser appointed to judge an event. */
export interface Judge {
  user_id: string;
  appointed_at: string;
}

/** Names a person on an event's page, as `person` does with the page's names. */
export type Who = (id: string | null | undefined, place?: Place) => string;

/** Says when something happens, as `when` does on the page. */
export type When = (at: string) => string;

/** Says whether a registration is a player the organiser entered, who has no account. */
export const entered = (registration: Registration) =>
  Boolean(registration.player_name) && !registration.deleted;

/** Says whether a table's result has been recorded. */
export const recorded = (table: RoundTable) =>
  (table.first_wins ?? null) !== null;

/** Says whether a player sits at a table. */
const seated = (table: RoundTable, player: string) =>
  table.first_id === player || table.second_id === player;

/** The table of a round where a player sits, if they play in it. */
export const seatOf = (round: RoundTable[], player: string) =>
  round.find(table => seated(table, player));

/**
 * The tables of a round whose result a reader may record: their own, or
 * every one for the organiser. A bye has no result to record.
 */
export const reportable = (
  round: RoundTable[],
  reader: string,
  organiser: boolean,
) =>
  round.filter(
    table => table.second_id && (organiser || seated(table, reader)),
  );

/** The members of an event's group the organiser may appoint to judge it: not the organiser, and not a judge already. */
export const appointable = (
  members: string[],
  judges: Judge[],
  organiser: string,
) =>
  members.filter(
    member =>
      member !== organiser && !judges.some(judge => judge.user_id === member),
  );

/** The most Swiss rounds an event plans, and the fewest and most players its top cut takes, as the service checks them. */
export const plannable = {rounds: 20, cutLeast: 2, cutMost: 256};

/** How many times the core plays an event out when its outcomes are too many to count. */
export const cutRuns = 1000;

/**
 * A table as the core reads it: its players and the games each won, and the
 * games drawn, each left out until it is known, since the core takes an
 * absent value but not an empty one.
 */
export function playedTable(table: RoundTable): PlayedTable {
  const known = {
    first: table.first_id,
    second: table.second_id,
    first_wins: table.first_wins,
    second_wins: table.second_wins,
    drawn_games: table.draws,
  };
  return Object.fromEntries(
    Object.entries(known).filter(
      ([, value]) => value !== null && value !== undefined,
    ),
  );
}

/** What the core's `cut_odds` is asked for an event. */
export interface CutQuestion {
  players: string[];
  tables: PlayedTable[];
  projection: Projection;
}

/**
 * The chances of a match between two players neither of whom is favoured:
 * a win as likely as a loss, and a share drawn, as the core takes them; none
 * for even chances and no draws.
 */
export const evenRates = (drawn: number): MatchRates | undefined =>
  drawn > 0
    ? {win: (1 - drawn) / 2, draw: drawn, loss: (1 - drawn) / 2}
    : undefined;

/**
 * The question of each player's chance of making an event's top cut: the
 * players in the order of the standings, every table paired, and the Swiss
 * rounds still to play, the round in progress among them. Every match left
 * is as likely won as lost, with the share `drawn` drawn, and the runs' seed is the first 32 bits of the
 * event's id, the most the core takes, so the page gives everyone the same
 * answer. The event is scored as its game's tournament rules score it, as the
 * core's `scoring` gives them. Nothing is asked until the organiser plans both
 * the rounds and the cut and a round has been paired, nor for a game the core
 * has no scoring for.
 */
export function cutQuestion(
  held: GroupEvent,
  scoring: Scoring | undefined,
  rounds: RoundTable[][],
  standings: Standing[],
  reader: string,
  drawn: number,
): CutQuestion | undefined {
  if (!held.swiss_rounds || !held.top_cut || !standings.length || !scoring) {
    return undefined;
  }
  const finished = rounds.filter(round =>
    round.every(table => !table.second_id || recorded(table)),
  ).length;
  const players = standings.map(standing => standing.user_id);
  return {
    players,
    tables: rounds.flat().map(playedTable),
    projection: {
      scoring,
      rounds: Math.max(0, held.swiss_rounds - finished),
      cut: held.top_cut,
      rates: evenRates(drawn),
      player: players.includes(reader) ? reader : undefined,
      runs: cutRuns,
      seed: Number.parseInt(held.event_id.replaceAll('-', '').slice(0, 8), 16),
    },
  };
}
