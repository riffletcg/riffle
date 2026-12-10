/**
 * A made-up game built from units, laid out as the release step lays out its
 * rows in the catalog: its row of the `games` table, its units, the upgrades
 * they may take, and the points each costs under two editions of its rules.
 * Every name and number is written for the tests.
 */
import {day, json, parquet, type Fields, type Files} from './dataset.ts';

const game = 'swl';
const seen = {first_seen: day, last_seen: day, retired_at: null};

/** The game's name and the notice its source asks for, as the release carries them. */
export const unitGame = {
  code: game,
  name: 'Star Wars: Legion',
  notice: 'Written for the tests: the notice the units’ source asks for.',
};

/** Two editions of the rules: one in force, and an older one it replaced. */
const editions = [
  {id: 'swl-2026-06', name: 'June 2026 points', from: '2026-06-01'},
  {id: 'swl-2026-01', name: 'January 2026 points', from: '2026-01-15'},
];

/**
 * The editions as the catalog's one `rules_editions` table holds them, beside
 * the other games' (`rules.ts`).
 */
export const unitEditions = editions.map(edition => ({
  edition_id: edition.id,
  game_id: game,
  kind: 'points',
  name: edition.name,
  valid_from: edition.from,
  valid_to: '',
  valid_from_basis: 'announced',
  document_id: '',
  recorded_at: day,
  updated_at: day,
}));

/** The units, each with its points under each edition, newest first. */
export const units = [
  {
    item_id: 'swl-test-troopers',
    name: 'Test Troopers',
    faction: 'empire',
    role: 'corps',
    unique: false,
    models: 4,
    points: [46, 44],
  },
  {
    item_id: 'swl-test-commander',
    name: 'Test Commander',
    faction: 'empire',
    role: 'commander',
    unique: true,
    models: 1,
    points: [190, 190],
  },
];

/** The upgrades, each with the slot it fills and its points under each edition. */
const upgrades = [
  {
    item_id: 'swl-test-rifle',
    name: 'Test Rifle',
    slot: 'heavy weapon',
    points: [20, 24],
  },
  {item_id: 'swl-test-scope', name: 'Test Scope', slot: 'gear', points: [4, 4]},
];

const costs = (item_id: string, points: number[], models: number) =>
  editions.map((edition, at) => ({
    item_id,
    context_id: item_id,
    edition_id: edition.id,
    cost_type: 'points',
    models_min: models,
    models_max: models || null,
    recorded_at: day,
    game_id: game,
    amount: points[at],
  }));

/** The game's rows of the catalog's `items` table. */
export const unitItems: Fields[] = [
  ...units.map(unit => ({...unit, component: 'unit'})),
  ...upgrades.map(upgrade => ({...upgrade, component: 'upgrade'})),
].map(({item_id, name, component}) => ({
  item_id,
  game_id: game,
  component,
  name,
  collectible: true,
  merged_into: null,
  ...seen,
}));

/** The source the game's own unit columns come from, as the manifest credits it. */
export const unitAttribution = {
  source: 'legion',
  text: unitGame.notice,
  columns: ['swl_units.one_per_army'],
  used_under: 'test',
};

/** The game's tables and files in the catalog release. */
export function unitFiles(): {
  tables: Array<[string, Uint8Array]>;
  files: Files;
} {
  const tables: Array<[string, Uint8Array]> = [
    [
      'games',
      parquet(
        [
          {name: 'game_id', kind: 'string'},
          {name: 'name', kind: 'string'},
          {name: 'components', kind: 'list'},
        ],
        [{game_id: game, name: unitGame.name, components: ['unit', 'upgrade']}],
      ),
    ],
    [
      'units',
      parquet(
        [
          {name: 'item_id', kind: 'string'},
          {name: 'game_id', kind: 'string'},
          {name: 'faction', kind: 'string'},
          {name: 'role', kind: 'string'},
        ],
        units.map(unit => ({...unit, game_id: game})),
      ),
    ],
  ];
  const files: Files = new Map();
  const item = (id: string) => unitItems.filter(row => row.item_id === id);
  for (const unit of units) {
    files.set(
      `items/${unit.item_id}.json`,
      json({
        items: item(unit.item_id),
        units: [
          {
            item_id: unit.item_id,
            game_id: game,
            faction: unit.faction,
            keywords: unit.unique ? ['Test Keyword'] : [],
            role: unit.role,
            extra: '{}',
            ...seen,
          },
        ],
        swl_units: [
          {
            item_id: unit.item_id,
            game_id: game,
            one_per_army: unit.unique,
            ...seen,
          },
        ],
        costs: costs(unit.item_id, unit.points, unit.models),
        // Only the troopers have upgrade slots: a heavy weapon and two gear.
        options:
          unit.role === 'corps'
            ? editions.flatMap(edition =>
                upgrades.map(upgrade => ({
                  item_id: unit.item_id,
                  option_id: upgrade.item_id,
                  option_group: upgrade.slot,
                  edition_id: edition.id,
                  game_id: game,
                  min: 0,
                  max: upgrade.slot === 'gear' ? 2 : 1,
                  ...seen,
                })),
              )
            : [],
      }),
    );
  }
  for (const upgrade of upgrades) {
    files.set(
      `items/${upgrade.item_id}.json`,
      json({
        items: item(upgrade.item_id),
        costs: costs(upgrade.item_id, upgrade.points, 0),
      }),
    );
  }
  return {tables, files};
}
