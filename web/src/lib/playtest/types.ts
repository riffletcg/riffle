/**
 * What the rules engine is handed and answers with, as the playtest page
 * reads it. Every argument and answer crosses to the engine as JSON text; an
 * answer that could not be given holds only its problems, each a stable code
 * with values that the page words from its own messages.
 */
import described from 'virtual:riffle-engine-version';
import {isGame, type Game} from '../games.ts';
import type {Problem} from '../problems.ts';

/** How far a card's behaviour is trusted, from least to most. */
export type Status = 'written' | 'executes' | 'tested';

/**
 * An answer from the engine: what was asked for, or only its problems. A
 * refusal holds none of the answer's fields, which keeps the two apart.
 */
export type Answer<T> =
  | (T & {problems: Problem[]})
  | ({problems: Problem[]} & {[K in keyof T]?: never});

/** Says whether an answer holds what was asked for. */
export function given<T extends object>(
  answer: Answer<T>,
  field: NoInfer<keyof T>,
): answer is T & {problems: Problem[]} {
  return field in answer;
}

/** A game the engine plays. */
export type Played = Game;

/** A section of a list a game reads beyond the main deck, and what it does with the section's cards. */
export interface Section {
  name: string;
  /** Dealt beside the deck as the hero or in play, kept outside the game, or the commander. */
  role: 'hero' | 'beside' | 'outside' | 'commander';
  /** The most cards the section may hold, where the game limits it, such as Magic's two partner commanders. */
  most?: number;
}

/** What the engine plays of a game, as its `version()` describes it. */
export interface Described {
  sections: Section[];
  /** The outcomes a goldfish game of it can be asked about, such as `damage` and `lands`. */
  outcomes: string[];
  /** The opening hand: a number of cards, or the hero's intellect. */
  hand: number | 'intellect';
  /** Whether a player may mulligan, and so whether a pilot takes a mulligan table. */
  mulligan: boolean;
  /** What the game calls each of its zones, by the engine's name for the zone. */
  zones: Record<string, string>;
}

/**
 * The engine's description of itself, read from it as the site was built:
 * the games it plays and what each plays, and the policies and pilots that
 * can play a seat.
 */
export const engine: Versions = described;

/** The games the engine plays that the site has pages for, Magic first, in the order the page offers them. */
export const played: readonly Played[] = engine.games.filter(isGame);

/** Says whether a word names a game the engine plays. */
export function isPlayed(word: unknown): word is Played {
  return played.includes(word as Played);
}

/**
 * A policy that can play a seat, by its name and version, with the
 * parameters it takes and the value each takes when it is not given, such
 * as the table of opening hands a pilot keeps.
 */
export interface Policy {
  name: string;
  version: string;
  params: string[];
  defaults: Record<string, unknown>;
}

/**
 * The engine's versions; every policy that can play a seat, its own and then
 * each game's pilots; the policies that can play a seat of each game; the
 * games it plays; and what each plays.
 */
export interface Versions {
  engine: string;
  language: string;
  experiment: string;
  policies: Policy[];
  seats: Record<string, Policy[]>;
  games: string[];
  played: Record<string, Described>;
}

/** One line of a list, with what the engine can do with its card. */
export interface CoveredCard {
  line: number;
  name: string;
  section: string;
  count: number;
  item_id: string | null;
  status: Status | null;
}

/**
 * What the engine can play of a list: each card, the core's findings on the
 * list's lines, and what a run would refuse the list's deck for.
 */
export interface Coverage {
  cards: CoveredCard[];
  lowest: Status | null;
  playable: boolean;
  list_problems: Problem[];
  refusals: Problem[];
}

/** A behaviour document, as a behaviours release publishes one for each item. */
export interface BehaviourDocument {
  language_version: string;
  item_id: string;
  status: Status;
  [field: string]: unknown;
}

/** A release, as another release names it as its source. */
export interface Built {
  dataset: string;
  version: string;
  manifest_sha256: string;
}

/**
 * The catalog release and the behaviours release built from it, as the
 * server pairs them: the behaviours by their version and the parts of their
 * release manifest the engine reads.
 */
export interface Paired {
  catalog: Built;
  behaviours: {version: string; manifest: string};
}

/** What the page has read of the releases a playtest uses. */
export interface Releases extends Paired {
  /** The published text of each item's behaviour document, as far as asked; none where the release has none. */
  documents: Map<string, string | null>;
}

/** A seat that a policy plays in an experiment, by its name and version, with its budget. */
export interface Pilot {
  name: string;
  version: string;
  playouts?: number;
}

/** What a person asks an experiment to estimate. */
export type Experiment = {
  game: Played;
  games: number;
  seed: number;
  turns: number;
  /** Run with cards below `tested`, and say so in the result. */
  partial: boolean;
} & (
  | {kind: 'goldfish'; damage: number; lands?: number; cast?: string}
  | {kind: 'matchup'; pilots: [Pilot, Pilot]}
);

/** One estimate of a run, as the engine writes it. */
export interface Estimate {
  statistic: string;
  subject: string;
  turn: number | null;
  successes: number | null;
  value: number | null;
  n: number;
  interval_low: number | null;
  interval_high: number | null;
  method: string;
  exact_numerator: string | null;
  exact_denominator: string | null;
  exact_value: number | null;
  within: boolean | null;
}

/** What a run was, as far as the page shows it. */
export interface Ran {
  experiment: {
    definition: {games: number};
    releases: {catalog: Built; behaviours: {version: string}};
    coverage: {items_below: Array<{item_id: string; status: Status | null}>};
    exact_checks: {checked: number; outside: number; passed: boolean};
  };
  estimates: Estimate[];
}

/** The estimates of one statistic about one subject, which one chart shows. */
export interface Group {
  statistic: string;
  subject: string;
  /** Whether each estimate is a share of games, or else a mean number of turns. */
  share: boolean;
  estimates: Estimate[];
}

/** How a seat is played in a game a person plays: by them, or by a policy with its budget. */
export interface Plays {
  policy: string;
  playouts?: number;
}

/** A game in progress, as the engine keeps it: the seed, the table, and every choice so far. */
export interface State {
  version: string;
  game: string;
  seed: number;
  table: {
    game?: Played;
    seats: Array<{deck: Array<{item_id: string; count: number}>; plays: Plays}>;
    behaviours: BehaviourDocument[];
    turns: number;
    goldfish: boolean;
  };
  log: number[];
}

/** An object a seat can see. */
export interface Seen {
  id: number;
  name: string;
  controller: number;
  tapped: boolean;
  power: number | null;
  toughness: number | null;
}

/**
 * One of a game's zones as a seat sees it: by the engine's name for it and by
 * what the game calls it, such as Flesh and Blood's `arena` for the
 * battlefield, with how many cards it holds.
 */
export interface SeenZone {
  zone: string;
  called: string;
  count: number;
  /** Its cards in order, where the seat can see into it: every zone but a library and another player's hidden zones. */
  cards?: Seen[];
}

/** One player as a seat sees them. */
export interface SeenPlayer {
  life: number;
  /** The player's own zones, in the order the game declares them. */
  zones: SeenZone[];
  /** The cards in the player's hidden zones that have been revealed there, which every seat knows. */
  revealed?: Seen[];
  /** The action points, in a game that counts them, while there are any. */
  actions?: number;
}

/**
 * A game as one seat sees it. A seat that controls another player's turn, as
 * Mindslaver lets it, sees what that player sees as well.
 */
export interface View {
  seat: number;
  turn: number;
  active: number;
  step: string;
  players: SeenPlayer[];
  /** The zones the players share, in the order the game declares them: Magic's battlefield, stack, exile, and command zone. */
  zones: SeenZone[];
}

/** One of the zones given, by the engine's name for it; nothing for a zone the game does not have. */
export const zoneOf = (zones: SeenZone[], zone: string) =>
  zones.find(seen => seen.zone === zone);

/** A decision, or an option, as the engine names it: a word, or a word with its values. */
export type Named = string | Record<string, unknown>;

/** The word a decision or an option is named by. */
export function kindOf(named: Named): string {
  return typeof named === 'string' ? named : Object.keys(named)[0];
}

/** One option offered, with the name of the object it is about. */
export interface Offered {
  choice: Named;
  name: string | null;
}

/** Where a game stands after a reset or a step. */
export interface Observation {
  state: State;
  turn: number;
  over: boolean;
  winner: number | null;
  asking: {seat: number; asked: Named; options: Offered[]} | null;
  view: View;
}

/** One decision a person made, as the page words it. */
export interface Decided {
  asked: Named;
  chosen: Offered;
  /** The place of the chosen option among those offered. */
  place: number;
  turn: number;
  step: string;
}
