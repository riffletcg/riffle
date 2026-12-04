/**
 * A playtest: what the page hands the rules engine and how it reads what
 * comes back.
 *
 * The engine runs in a dedicated worker. It reads a catalog release's names
 * and products, a behaviours release as the release step publishes it, and
 * the list's text, and answers with JSON. Its problems are stable codes with
 * values, which the page words from its own messages.
 *
 * The catalog is handed over with the identity of the release it was read
 * from: its dataset, its version, and the SHA-256 of its manifest. The
 * behaviours release's manifest names the catalog release it was built from
 * the same way, so the engine refuses, in coverage and in a run alike,
 * behaviours built from another catalog release, and a run names the real
 * catalog release it used.
 */
import type {SearchData} from './catalog.ts';
import type {Game} from './games.ts';
import type {Problem} from './problems.ts';
import {sendTo, type Call} from './worker.ts';

/** How far a card's behaviour is trusted, from least to most. */
export type Status = 'written' | 'executes' | 'tested';

/** A problem the engine names, for the page to word. */
export interface EngineProblem {
  code: string;
  params: Record<string, unknown>;
}

/**
 * The problem the page shows for one the engine gave. A refused run or
 * definition carries the problem that refused it as its `reason`, which is
 * shown in its place: its items named as cards, the releases it names by
 * their versions, and the players by name and version.
 */
export function refusalOf(
  problem: Problem,
  nameOf: (item: string) => string,
): Problem {
  const reason = problem.params.reason as Partial<Problem> | undefined;
  if (typeof reason?.code !== 'string') {
    return problem;
  }
  const said = (value: unknown): string | number => {
    if (typeof value === 'string' || typeof value === 'number') {
      return value;
    }
    if (Array.isArray(value)) {
      return value.map(said).join(', ');
    }
    const fields = (value ?? {}) as Record<string, unknown>;
    if (typeof fields.item_id === 'string') {
      return nameOf(fields.item_id);
    }
    return [fields.name, fields.version].filter(Boolean).join(' ');
  };
  const values = reason.params ?? {};
  const params: Record<string, unknown> = Object.fromEntries(
    Object.entries(values).map(([name, value]) => [name, said(value)]),
  );
  if (Array.isArray(values.items)) {
    params.count = values.items.length;
  }
  return {code: reason.code, params};
}

/** An answer from the engine: what was asked for, or only its problems. */
export type Answer<T> =
  (T & {problems: unknown[]}) | {problems: EngineProblem[]};

/** Says whether an answer holds what was asked for. */
export function given<T extends object>(
  answer: Answer<T>,
  field: keyof T,
): answer is T & {problems: unknown[]} {
  return field in answer;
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

export interface Coverage {
  cards: CoveredCard[];
  lowest: Status | null;
  playable: boolean;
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

/** What the page has read of the releases a playtest uses. */
export interface Releases {
  catalog: Built;
  /** The behaviours release: its version, and its manifest as published. */
  behaviours: {version: string; manifest: string};
  /** The published text of each item's behaviour document, as far as asked; none where the release has none. */
  documents: Map<string, string | null>;
}

/** The games the engine plays, in the order the page offers them. */
export const played = ['mtg', 'fab'] as const satisfies readonly Game[];
export type Played = (typeof played)[number];

/** Says whether a word names a game the engine plays. */
export function isPlayed(word: unknown): word is Played {
  return played.includes(word as Played);
}

/** The behaviour documents read so far, leaving out the items that have none. */
export function documentsOf(releases: Releases): BehaviourDocument[] {
  return [...releases.documents.values()].flatMap(text =>
    text === null ? [] : [JSON.parse(text) as BehaviourDocument],
  );
}

/**
 * The behaviours release as the engine reads a published one: the game whose
 * behaviours to read, its manifest, and the documents read so far by their
 * paths in the release. An item with no document has no behaviour.
 */
export function behavioursOf(releases: Releases, game: Played) {
  return {
    game,
    release: releases.behaviours.manifest,
    documents: Object.fromEntries(
      [...releases.documents].flatMap(([item, text]) =>
        text === null ? [] : [[`behaviours/${item}.json`, text]],
      ),
    ),
  };
}

/**
 * The catalog release as the engine reads it: its identity, the names and
 * products a list is matched by, and, for a run, the rows of the items the
 * lists hold.
 */
export function catalogOf(
  catalog: Built,
  search: Pick<SearchData, 'listNames' | 'listProducts'>,
  rows?: unknown[],
): string {
  return JSON.stringify({
    ...catalog,
    names: search.listNames,
    products: search.listProducts,
    ...(rows ? {rows} : {}),
  });
}

/**
 * What an experiment is handed: the list, the catalog with the rows of the
 * items the lists hold, the behaviours read so far, and the opponent's list
 * for a matchup.
 */
export function runInputs(
  game: Played,
  releases: Releases,
  search: Pick<SearchData, 'listNames' | 'listProducts' | 'itemRows'>,
  items: string[],
  list: string,
  opponent?: string,
): string {
  const rows = [...new Set(items)].flatMap(item =>
    search.itemRows.has(item) ? [search.itemRows.get(item)!] : [],
  );
  return JSON.stringify({
    list,
    catalog: catalogOf(releases.catalog, search, rows),
    behaviours: behavioursOf(releases, game),
    ...(opponent === undefined ? {} : {opponent}),
  });
}

// The sections a seat is dealt: the main deck, and in Flesh and Blood the
// hero, weapons, and equipment, which start in the arena.
const dealt = new Set(['main', 'hero', 'weapons', 'equipment']);

/** The cards a seat is dealt from a list, each with its count. */
export function deck(coverage: Coverage) {
  return coverage.cards.flatMap(card =>
    dealt.has(card.section) && card.item_id
      ? [{item_id: card.item_id, count: card.count}]
      : [],
  );
}

/** A seat that a policy plays, by its name and version, with its budget. */
export interface Pilot {
  name: 'random' | 'search';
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

/** The pilot that plays each game's deck out alone. */
const goldfishPilots = {
  // It keeps a hand of seven with two to five lands, and any smaller hand
  // with one to five.
  mtg: {
    name: 'curve',
    version: '2',
    keep: [
      [2, 5],
      [2, 5],
      [1, 5],
    ],
  },
  fab: {name: 'strike', version: '1'},
} satisfies Record<Played, object>;

/** Whether a game's goldfish can be asked how many lands are played; Flesh and Blood has none. */
export const countsLands = (game: Played) => game === 'mtg';

/** The experiment's definition, in the engine's schema. */
export function definition(experiment: Experiment, catalog: Built): string {
  const run =
    experiment.kind === 'goldfish'
      ? {
          kind: 'goldfish',
          turns: experiment.turns,
          on_the_play: true,
          policy: goldfishPilots[experiment.game],
          outcomes: [
            {damage: experiment.damage},
            ...(experiment.lands === undefined
              ? []
              : [{lands: experiment.lands}]),
            ...(experiment.cast ? [{cast: experiment.cast}] : []),
          ],
        }
      : {
          kind: 'matchup',
          opponent: 'opponent.txt',
          turns: experiment.turns,
          policies: experiment.pilots.map(({name, version, playouts}) =>
            name === 'search' ? {name, version, playouts} : {name, version},
          ),
        };
  return JSON.stringify({
    schema_version: '0.2.0',
    name: `A ${experiment.kind} playtest`,
    description: 'Run in the browser from the playtest page.',
    license: 'CC0-1.0',
    game: experiment.game,
    list: 'list.txt',
    releases: {
      catalog: {
        path: 'catalog.json',
        dataset: catalog.dataset,
        version: catalog.version,
      },
      behaviours: 'behaviours',
    },
    coverage: {required_status: 'tested', partial: experiment.partial},
    seed: experiment.seed,
    games: experiment.games,
    run,
  });
}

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

/** Groups a run's estimates by statistic and subject, in the order the run gave them. */
export function grouped(estimates: Estimate[]): Group[] {
  const groups = new Map<string, Group>();
  for (const estimate of estimates) {
    // A mean of turns in a goldfish run is one chart across every outcome.
    const mean = estimate.method !== 'wilson';
    const key = mean
      ? estimate.statistic
      : `${estimate.statistic}\t${estimate.subject}`;
    if (!groups.has(key)) {
      groups.set(key, {
        statistic: estimate.statistic,
        subject: mean ? '' : estimate.subject,
        share: !mean,
        estimates: [],
      });
    }
    groups.get(key)!.estimates.push(estimate);
  }
  // A matchup's shares are one chart: each deck's wins and the draws.
  const won = [...groups.values()].filter(
    group => group.statistic === 'won' || group.statistic === 'drawn',
  );
  const rest = [...groups.values()].filter(group => !won.includes(group));
  return won.length
    ? [
        {
          statistic: 'won',
          subject: '',
          share: true,
          estimates: won.flatMap(group => group.estimates),
        },
        ...rest,
      ]
    : rest;
}

/** How a seat is played in a game a person plays: by them, or by a policy. */
export type Plays =
  | {policy: 'person'}
  | {policy: 'random'}
  | {policy: 'search'; playouts: number};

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

/** A game as one seat sees it. */
export interface View {
  seat: number;
  turn: number;
  active: number;
  step: string;
  players: Array<{
    life: number;
    library: number;
    hand: number;
    cards: Seen[] | null;
    graveyard: Seen[];
    /** The cards pitched for resources this turn, in a game that keeps them apart. */
    pitch?: Seen[];
    /** How many cards the arsenal holds, and the seat's own. */
    arsenal?: number;
    arsenal_cards?: Seen[];
    /** The action points, in a game that counts them. */
    actions?: number;
  }>;
  battlefield: Seen[];
  stack: Seen[];
  exile: Seen[];
}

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

/** The engine in a dedicated worker, as the page calls it. */
export interface Engine {
  /** Calls one of the engine's functions and reads its answer. */
  ask: <T>(name: string, ...args: unknown[]) => Promise<Answer<T>>;
  /** Stops the worker, and with it anything it was working on. */
  stop: () => void;
}

/** Starts the engine in a worker of its own. */
export function startEngine(): Engine {
  const worker = new Worker(new URL('./engine.worker.ts', import.meta.url), {
    type: 'module',
  });
  const call: Call = sendTo(worker);
  return {
    ask: async (name, ...args) =>
      JSON.parse((await call(name, args)) as string),
    stop: () => worker.terminate(),
  };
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

/**
 * Plays a saved game again from its seed, giving the person's choices in the
 * order its log holds them. The policies' choices are made again by the
 * engine, which makes them alike, so the replay ends where the game was
 * saved; a log that does not replay so is refused.
 */
export async function replay(
  saved: State,
  ask: Engine['ask'],
): Promise<Answer<{observed: Observation; decided: Decided[]}>> {
  let observed = await ask<Observation>(
    'reset',
    saved.seed,
    JSON.stringify(saved.table),
  );
  const decided: Decided[] = [];
  while (given(observed, 'state') && !observed.over) {
    const at = observed.state.log.length;
    if (at >= saved.log.length) {
      break;
    }
    const action = saved.log[at];
    const option = observed.asking?.options[action];
    if (option) {
      decided.push({
        asked: observed.asking!.asked,
        chosen: option,
        place: action,
        turn: observed.view.turn,
        step: observed.view.step,
      });
    }
    observed = await ask<Observation>(
      'step',
      JSON.stringify(observed.state),
      action,
    );
  }
  if (!given(observed, 'state')) {
    return observed;
  }
  const same =
    observed.state.log.length === saved.log.length &&
    observed.state.log.every((place, at) => place === saved.log[at]);
  return same
    ? {observed, decided, problems: []}
    : {problems: [{code: 'site.replay_differs', params: {}}]};
}
