/**
 * What the playtest page hands the rules engine: the catalog release and the
 * behaviours release as the engine reads them, a seat's deck, and an
 * experiment's definition and inputs.
 *
 * The catalog is handed over with the identity of the release it was read
 * from: its dataset, its version, and the SHA-256 of its manifest. The
 * behaviours release names the catalog release it was built from the same
 * way, so the engine refuses, in coverage and in a run alike, behaviours
 * built from another catalog release, and a run names the real catalog
 * release it used.
 */
import type {SearchData} from '../catalog.ts';
import {
  engine,
  type BehaviourDocument,
  type Built,
  type Coverage,
  type Experiment,
  type Played,
  type Releases,
} from './types.ts';

/** The version of the engine's experiment schema the page writes its definitions in. */
const schemaVersion = '0.5.0';

/**
 * The engine's own policies, which play a seat of any game, in the engine's
 * order: those every game's seats can be played by. A person may choose any
 * of them to play a seat of a matchup.
 */
export const seatPolicies: readonly string[] = engine.policies
  .filter(policy =>
    Object.values(engine.seats).every(seats =>
      seats.some(seat => seat.name === policy.name),
    ),
  )
  .map(policy => policy.name);

/** Says whether a policy looks ahead, and so takes a number of playouts. */
export const searches = (policy: string) =>
  engine.policies.some(
    each => each.name === policy && each.params.includes('playouts'),
  );

/** The behaviour documents read so far, leaving out the items that have none. */
export function documentsOf(releases: Releases): BehaviourDocument[] {
  return [...releases.documents.values()].flatMap(text =>
    text === null ? [] : [JSON.parse(text) as BehaviourDocument],
  );
}

/**
 * The behaviours release as the engine reads a published one: the game whose
 * behaviours to read, its release manifest, and the documents read so far by
 * their paths in the release. An item with no document has no behaviour.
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

/**
 * The sections of a game's list a seat is dealt: the main deck, and those the
 * engine starts beside it, as Flesh and Blood's hero, weapons, and equipment.
 */
function dealt(game: Played): Set<string> {
  const beside = (engine.played[game]?.sections ?? []).filter(
    section => section.role === 'hero' || section.role === 'beside',
  );
  return new Set(['main', ...beside.map(section => section.name)]);
}

/** The cards a seat of a game is dealt from a list, each with its count. */
export function deck(coverage: Coverage, game: Played) {
  const sections = dealt(game);
  return coverage.cards.flatMap(card =>
    sections.has(card.section) && card.item_id
      ? [{item_id: card.item_id, count: card.count}]
      : [],
  );
}

/**
 * The pilot that plays a game's deck out alone: the first of the game's own
 * pilots, which play a seat of it beside the engine's own policies. It keeps
 * opening hands by the table the engine gives as its default.
 */
export function goldfishPilot(game: Played) {
  const pilot =
    (engine.seats[game] ?? []).find(
      seat => !seatPolicies.includes(seat.name),
    ) ?? engine.policies[0];
  return {name: pilot.name, version: pilot.version};
}

/** Whether a game's goldfish can be asked how many lands are played. */
export const countsLands = (game: Played) =>
  engine.played[game]?.outcomes.includes('lands') ?? false;

/** The experiment's definition, in the engine's schema. */
export function definition(experiment: Experiment, catalog: Built): string {
  const run =
    experiment.kind === 'goldfish'
      ? {
          kind: 'goldfish',
          turns: experiment.turns,
          on_the_play: true,
          policy: goldfishPilot(experiment.game),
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
            searches(name) ? {name, version, playouts} : {name, version},
          ),
        };
  return JSON.stringify({
    schema_version: schemaVersion,
    name: `A ${experiment.kind} playtest`,
    description: 'Run in the browser from the playtest page.',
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
