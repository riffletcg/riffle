/**
 * The made-up catalog: the core's own fixtures (`core/contracts/fixtures`),
 * so a search here answers as the core's vectors say, laid out as the release
 * step lays out the catalog: a manifest, the items and sets as Parquet tables
 * of the columns the site reads, a CSV of the sets, one JSON file of every
 * table's rows for each item and set, and the formats.
 */
import {writeCsv} from '../../src/lib/csv.ts';
import {
  day,
  json,
  list,
  listed,
  manifest,
  parquet,
  readCore,
  text,
  type CoreRow,
  type Fields,
  type Files,
} from './dataset.ts';
import {unitAttribution, unitFiles, unitItems} from './units.ts';

/** The sets each game's printings are in, by set id. */
export const sets = {
  mtg: [
    {
      set_id: 'set-m3c',
      code: 'M3C',
      name: 'Modern Horizons 3 Commander',
      released_at: '2024-06-14',
      card_count: 1,
    },
    {
      set_id: 'set-c21',
      code: 'C21',
      name: 'Commander 2021',
      card_count: 1,
      released_at: '2021-04-23',
    },
    {
      set_id: 'set-sta',
      code: 'STA',
      name: 'Strixhaven Mystical Archive',
      card_count: 1,
      released_at: '2021-04-23',
    },
    {
      set_id: 'set-zen',
      code: 'ZEN',
      name: 'Zendikar',
      card_count: 1,
      released_at: '2009-10-02',
    },
    {
      set_id: 'set-unf',
      code: 'UNF',
      name: 'Unfinity',
      released_at: '2022-04-01',
      // A set whose printings the catalog does not hold has no count.
      card_count: null,
    },
  ],
  fab: [
    {
      set_id: 'set-wtr',
      code: 'WTR',
      name: 'Welcome to Rathe',
      released_at: '2019-10-11',
      card_count: 3,
    },
  ],
};

/**
 * Flesh and Blood's printings: one card id in two editions, as the game prints
 * it, with the edition and art variation as a release holds them.
 */
export const fabPrintings = [
  {
    product_id: 'wtr-001-alpha',
    item_id: 'bravo',
    number: 'WTR001',
    edition: 'alpha',
    art_variation: 'none',
  },
  {
    product_id: 'wtr-001-unlimited',
    item_id: 'bravo',
    number: 'WTR001',
    edition: 'unlimited',
    art_variation: 'none',
  },
  {
    product_id: 'wtr-040-alpha',
    item_id: 'anothos',
    number: 'WTR040',
    edition: 'alpha',
    art_variation: 'none',
  },
  {
    product_id: 'wtr-043-alpha',
    item_id: 'crippling-crush-red',
    number: 'WTR043',
    edition: 'alpha',
    art_variation: 'extended_art',
  },
  {
    product_id: 'wtr-212-alpha',
    item_id: 'sink-below-red',
    number: 'WTR212',
    edition: 'alpha',
    art_variation: 'none',
  },
  {
    product_id: 'wtr-214-alpha',
    item_id: 'sink-below-blue',
    number: 'WTR214',
    edition: 'alpha',
    art_variation: 'none',
  },
];

/** A card of the catalog, with its printings. */
export interface Card {
  game: 'mtg' | 'fab';
  row: CoreRow;
  printings: Array<{
    product_id: string;
    set_id: string;
    number: string;
    extra: Fields;
  }>;
}

/** Each Magic card's mana cost, which the core's fixtures leave out; a land has none. */
const manaCosts: Record<string, string> = {
  'sol-ring': '{1}',
  'black-lotus': '{0}',
  'lightning-bolt': '{R}',
  counterspell: '{U}{U}',
  'llanowar-elves': '{G}',
  atraxa: '{G}{W}{U}{B}',
  krenko: '{2}{R}{R}',
  'goblin-guide': '{R}',
  'relentless-rats': '{1}{B}{B}',
  'fire-ice': '{1}{R} // {1}{U}',
  'lim-duls-vault': '{U}{B}',
  'twin-a': '{1}{U}',
  'twin-b': '{2}{U}',
};

/** Every card of the made-up catalog, in both games. */
export function cards(): Card[] {
  const found: Card[] = [];
  const mtg = readCore('fixtures/mtg.json');
  for (const core of mtg.rows as CoreRow[]) {
    const row = {
      ...core,
      fields: {...core.fields, mana_cost: manaCosts[core.id] ?? null},
    };
    const printings = (mtg.products as Array<Record<string, string>>)
      .filter(product => product.item_id === row.id)
      .map(product => ({
        product_id: product.product_id,
        set_id: `set-${product.set_code.toLowerCase()}`,
        number: product.collector_number,
        // A printing's frame, border, and promo are those its card's row gives, the usual ones elsewhere.
        extra: {
          promo: core.fields.promo ?? false,
          digital: false,
          border: core.fields.border ?? 'black',
          frame: core.fields.frame ?? '2015',
          playable: true,
        },
      }));
    found.push({game: 'mtg', row, printings});
  }
  for (const row of readCore('fixtures/fab.json').rows as CoreRow[]) {
    const printings = fabPrintings
      .filter(printing => printing.item_id === row.id)
      .map(printing => ({
        product_id: printing.product_id,
        set_id: 'set-wtr',
        number: printing.number,
        extra: {
          edition: printing.edition,
          art_variation: printing.art_variation,
        },
      }));
    found.push({game: 'fab', row, printings});
  }
  return found;
}

export const nameOf = (row: CoreRow) => list(row.fields.name)[0] as string;

/** How a card's rules text is said aloud, where the catalog says. */
const spoken: Record<string, string> = {
  'sol-ring': 'Tap: add two colourless mana.',
};

const seen = {first_seen: day, last_seen: day, retired_at: null};

/**
 * What the catalog holds of a few cards beyond their text and printings: how
 * their legality and wording have changed, their names in other languages,
 * their tags, how they stand to other cards, and how to tell a real copy.
 */
const extras: Record<string, Fields> = {
  'sol-ring': {
    legality_history: [
      ['vintage', '1993-08-05', '1994-01-01', 'legal', 'observed'],
      ['vintage', '1994-01-01', null, 'restricted', 'announced'],
      ['legacy', '2004-09-20', null, 'banned', 'announced'],
      ['commander', '2011-06-17', null, 'legal', 'observed'],
    ]
      .map(([format, from, to, status, basis]) => ({
        game_id: 'mtg',
        format,
        item_id: 'sol-ring',
        market: 'paper',
        valid_from: from,
        recorded_at: day,
        status,
        valid_to: to,
        valid_from_basis: basis,
        announcement_url: null,
      }))
      // A row recorded earlier, which the row above with the same key corrects.
      .concat({
        game_id: 'mtg',
        format: 'vintage',
        item_id: 'sol-ring',
        market: 'paper',
        valid_from: '1994-01-01',
        recorded_at: '2026-11-01T00:00:00Z',
        status: 'banned',
        valid_to: null,
        valid_from_basis: 'announced',
        announcement_url: null,
      }),
    text_history: [
      {
        item_id: 'sol-ring',
        face: 0,
        valid_from: '1993-08-05',
        recorded_at: day,
        game_id: 'mtg',
        name: 'Sol Ring',
        type_line: 'Mono Artifact',
        rules_text: '{T}: Add two colorless mana to your mana pool.',
        valid_to: '2004-10-04',
        valid_from_basis: 'observed',
      },
      {
        item_id: 'sol-ring',
        face: 0,
        valid_from: '2004-10-04',
        recorded_at: day,
        game_id: 'mtg',
        name: 'Sol Ring',
        type_line: 'Artifact',
        rules_text: '{T}: Add {C}{C}.',
        valid_to: null,
        valid_from_basis: 'observed',
      },
    ],
    item_translations: [
      ['de', 'Sol-Ring'],
      ['ja', '太陽の指輪'],
    ].map(([lang, name]) => ({
      item_id: 'sol-ring',
      face: 0,
      lang,
      source: 'scryfall',
      game_id: 'mtg',
      name,
      type_line: null,
      rules_text: null,
      official: true,
      translator: null,
      spoken_text: null,
      ...seen,
    })),
    item_tags: ['ramp', 'mana-rock'].map(tag => ({
      item_id: 'sol-ring',
      tag,
      source: 'scryfall',
      game_id: 'mtg',
      ...seen,
    })),
    authenticity_notes: [
      {
        product_id: 'sol-ring-m3c-283',
        note: 1,
        game_id: 'mtg',
        kind: 'back',
        text: 'Written for the tests: the border of the back is the same width all round.',
        source: 'riffle',
        photo_url: null,
      },
    ],
  },
  ...Object.fromEntries(
    [
      ['twin-a', 'twin-b'],
      ['twin-b', 'twin-a'],
    ].map(([item, related]) => [
      item,
      {
        relations: [
          {
            item_id: item,
            related_id: related,
            relation: 'meld_part',
            game_id: 'mtg',
            source: 'scryfall',
            ...seen,
          },
        ],
      },
    ]),
  ),
};

/** The tags the cards carry, as the catalog names them. */
const tags = [
  {tag: 'ramp', kind: 'item', source: 'scryfall', game_id: 'mtg', name: 'Ramp'},
  {
    tag: 'mana-rock',
    kind: 'item',
    source: 'scryfall',
    game_id: 'mtg',
    name: 'Mana rock',
  },
];

/** Every table's rows for one card, as the release step groups them. */
function catalogItem({game, row, printings}: Card) {
  const fields = row.fields;
  const legalities = Object.entries((fields.legalities ?? {}) as Fields).map(
    ([format, status]) => {
      const [name, market = 'paper'] = format.split('@');
      return {game_id: game, format: name, item_id: row.id, market, status};
    },
  );
  const own =
    game === 'mtg'
      ? {
          mtg_cards: [
            {
              item_id: row.id,
              game_id: game,
              mana_cost: fields.mana_cost ?? null,
              mana_value: fields.mana_value,
              colors: fields.colors,
              color_identity: fields.color_identity,
              keywords: [],
              layout: 'normal',
            },
          ],
          mtg_printings: printings.map(p => ({
            product_id: p.product_id,
            game_id: game,
            ...p.extra,
          })),
        }
      : {
          fab_cards: [
            {
              item_id: row.id,
              game_id: game,
              pitch: fields.pitch ?? null,
              cost: null,
              power: null,
              defense: null,
              life: null,
              intellect: null,
              classes: fields.classes,
              talents: [],
              card_types: [],
              subtypes: [],
            },
          ],
          fab_printings: printings.map(p => ({
            product_id: p.product_id,
            game_id: game,
            ...p.extra,
          })),
        };
  return {
    items: [
      {
        item_id: row.id,
        game_id: game,
        component: 'card',
        name: nameOf(row),
        collectible: true,
        merged_into: null,
        first_seen: day,
        last_seen: day,
      },
    ],
    faces: list(fields.name)
      .slice(0, 1)
      .map(name => ({
        item_id: row.id,
        face: 0,
        game_id: game,
        name,
        type_line: fields.type ?? null,
        rules_text: fields.text || null,
        cost: null,
        spoken_text: spoken[row.id] ?? null,
      })),
    legalities,
    rulings:
      row.id === 'sol-ring'
        ? [
            {
              item_id: row.id,
              published_at: '2021-03-19',
              source: 'wotc',
              game_id: game,
              text: 'This ruling was written for the tests.',
            },
          ]
        : [],
    printings: printings.map(p => ({
      product_id: p.product_id,
      game_id: game,
      item_id: row.id,
      set_id: p.set_id,
      collector_number: p.number,
      lang: 'en',
      rarity: fields.rarity ?? null,
      finishes: (fields.finishes as string[]) ?? ['nonfoil'],
    })),
    products: printings.map(p => ({
      product_id: p.product_id,
      game_id: game,
      product_type: 'card',
      set_id: p.set_id,
      name: nameOf(row),
    })),
    ...own,
    ...extras[row.id],
  };
}

/** Returns the catalog's files, as the release step writes them. */
export function catalogFiles(version: string, all: Card[]): Files {
  const files: Files = new Map();
  const setRows = Object.entries(sets).flatMap(([game, rows]) =>
    rows.map(set => ({...set, game_id: game, set_type: 'expansion'})),
  );
  const tables: Array<[string, Uint8Array]> = [
    [
      'items',
      parquet(
        [
          {name: 'item_id', kind: 'string'},
          {name: 'game_id', kind: 'string'},
          {name: 'name', kind: 'string'},
          {name: 'merged_into', kind: 'string'},
        ],
        [
          ...all.map(({game, row}) => ({
            item_id: row.id,
            game_id: game,
            name: nameOf(row),
            merged_into: null,
          })),
          ...unitItems,
        ],
      ),
    ],
    [
      'sets',
      parquet(
        [
          {name: 'set_id', kind: 'string'},
          {name: 'game_id', kind: 'string'},
        ],
        setRows,
      ),
    ],
  ];
  // A game built from units, which only a build that shows it has pages for.
  const units = unitFiles();
  tables.push(...units.tables);
  const described = manifest('catalog', version);
  files.set(
    'manifest.json',
    json({
      ...described,
      attributions: [...described.attributions, unitAttribution],
      croissant: 'croissant.json',
      tables: listed(tables),
    }),
  );
  for (const [table, body] of tables) {
    files.set(`${table}.parquet`, body);
  }
  for (const [path, body] of units.files) {
    files.set(path, body);
  }
  files.set(
    'croissant.json',
    json({
      '@context': {'@vocab': 'https://schema.org/'},
      '@type': 'sc:Dataset',
      conformsTo: 'http://mlcommons.org/croissant/1.0',
      name: 'catalog',
      description: 'Written for the tests.',
      license: 'https://creativecommons.org/licenses/by/4.0/',
      version,
      datePublished: day,
      creator: [{'@type': 'sc:Person', name: 'Riffle'}],
      distribution: [],
      recordSet: [],
    }),
  );
  files.set(
    'sets.csv',
    text(
      writeCsv(
        [
          'set_id',
          'game_id',
          'code',
          'name',
          'set_type',
          'released_at',
          'card_count',
        ],
        setRows.map(set => ({...set, card_count: set.card_count ?? ''})),
      ),
    ),
  );
  files.set(
    'tags.csv',
    text(writeCsv(['tag', 'kind', 'source', 'game_id', 'name'], tags)),
  );
  const items = all.map(card => catalogItem(card));
  for (const item of items) {
    files.set(`items/${item.items[0].item_id}.json`, json(item));
  }
  for (const set of setRows) {
    files.set(
      `sets/${set.set_id}.json`,
      json({
        sets: [set],
        products: items.flatMap(item =>
          item.products.filter(p => p.set_id === set.set_id),
        ),
        printings: items.flatMap(item =>
          item.printings.filter(p => p.set_id === set.set_id),
        ),
      }),
    );
  }
  const formats: Record<string, string> = {
    'mtg/commander': 'mtg-commander',
    'mtg/vintage': 'mtg-vintage',
    'mtg/cube': 'mtg-cube',
    'fab/pocket-guardian': 'fab-pocket-guardian',
  };
  for (const [path, example] of Object.entries(formats)) {
    files.set(
      `formats/${path}.json`,
      json(readCore(`format/examples/${example}.json`)),
    );
  }
  return files;
}
