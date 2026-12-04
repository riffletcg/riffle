/**
 * A made-up bucket of published datasets, for the tests.
 *
 * The cards are the core's own fixtures (`core/contracts/fixtures`), so a
 * search here answers as the core's vectors say. Each dataset is laid out as
 * the release step lays one out: a manifest, Parquet tables, a CSV beside each
 * flat table, and one JSON file of every table's rows for each item, set,
 * event, and list. The behaviours release is laid out as the release step
 * publishes the engine's: a manifest naming the catalog release it was built
 * from, and one document for each item, the engine's own for Magic and
 * made-up ones for Flesh and Blood. The values are written for the tests
 * and are not a record of any game.
 */
import {createHash} from 'node:crypto';
import {readdirSync, readFileSync} from 'node:fs';
import {parquetWriteBuffer} from 'hyparquet-writer';
import {writeCsv} from '../../src/lib/csv.ts';
import {core} from './core.ts';

const contracts = new URL('../../../core/contracts/', import.meta.url);
const readCore = (path: string) =>
  JSON.parse(readFileSync(new URL(path, contracts), 'utf8'));

type Fields = Record<string, unknown>;
interface CoreRow {
  id: string;
  fields: Fields;
}

/** The versions the bucket holds. */
export const versions = {
  catalog: '0.20261202.0',
  withdrawn: '0.20261130.0',
  search: '0.20261202.0',
  metagame: '0.20261202.0',
  recognition: '0.20261202.0',
  behaviours: '0.20261202.0',
};

const day = '2026-12-02T00:00:00Z';
const list = (value: unknown) => (Array.isArray(value) ? value : [value]);

/** The sets each game's printings are in, by set id. */
export const sets = {
  mtg: [
    {
      set_id: 'set-m3c',
      code: 'M3C',
      name: 'Modern Horizons 3 Commander',
      released_at: '2024-06-14',
    },
    {
      set_id: 'set-c21',
      code: 'C21',
      name: 'Commander 2021',
      released_at: '2021-04-23',
    },
    {
      set_id: 'set-sta',
      code: 'STA',
      name: 'Strixhaven Mystical Archive',
      released_at: '2021-04-23',
    },
    {
      set_id: 'set-zen',
      code: 'ZEN',
      name: 'Zendikar',
      released_at: '2009-10-02',
    },
    {
      set_id: 'set-unf',
      code: 'UNF',
      name: 'Unfinity',
      released_at: '2022-04-01',
    },
  ],
  fab: [
    {
      set_id: 'set-wtr',
      code: 'WTR',
      name: 'Welcome to Rathe',
      released_at: '2019-10-11',
    },
  ],
};

/** Flesh and Blood's printings: one card id in two editions, as the game prints it. */
const fabPrintings = [
  {
    product_id: 'wtr-001-alpha',
    item_id: 'bravo',
    number: 'WTR001',
    edition: 'Alpha',
    art_variation: '',
  },
  {
    product_id: 'wtr-001-unlimited',
    item_id: 'bravo',
    number: 'WTR001',
    edition: 'Unlimited',
    art_variation: '',
  },
  {
    product_id: 'wtr-040-alpha',
    item_id: 'anothos',
    number: 'WTR040',
    edition: 'Alpha',
    art_variation: '',
  },
  {
    product_id: 'wtr-043-alpha',
    item_id: 'crippling-crush-red',
    number: 'WTR043',
    edition: 'Alpha',
    art_variation: 'Extended art',
  },
];

/**
 * The made-up pictures of Flesh and Blood's cards, by file name, and the
 * printings each shows. Both printings of Bravo share one picture, so a
 * photo of it is asked about.
 */
export const pictures: Record<string, string[]> = {
  'anothos.png': ['wtr-040-alpha'],
  'bravo.png': ['wtr-001-alpha', 'wtr-001-unlimited'],
};

/** A picture's bytes: made up, and the same each time the tests read it. */
export const picture = (file: string) =>
  text(`A made-up picture of a card, ${file}`);

/**
 * Flesh and Blood's recognition index, by the one method the core makes
 * fingerprints by: the SHA-256 of a picture's file.
 */
function fabIndex(): Uint8Array {
  const method = 'exact-bytes-1';
  const entries = Object.entries(pictures).flatMap(([file, products]) => {
    const fingerprint = core.fingerprint_picture(
      method,
      picture(file),
    ).fingerprint!;
    return products.map(product_id => {
      const {number} = fabPrintings.find(p => p.product_id === product_id)!;
      return {
        product_id,
        finish: 'nonfoil',
        printed_number: number,
        lang: 'en',
        fingerprint,
      };
    });
  });
  const built = core.build_index(
    {
      game: 'fab',
      release: versions.recognition,
      model_version: method,
      metric: 'hamming',
      fingerprint_bytes: 32,
      threshold: 0.9,
      margin: 0.05,
      picture_weight: 1,
      code_weight: 0,
      number_weight: 0,
      language_weight: 0,
      code_vetoes: false,
    },
    entries,
  );
  return new Uint8Array(built.bytes);
}

interface Card {
  game: 'mtg' | 'fab';
  row: CoreRow;
  printings: Array<{
    product_id: string;
    set_id: string;
    number: string;
    extra: Fields;
  }>;
}

function cards(): Card[] {
  const found: Card[] = [];
  const mtg = readCore('fixtures/mtg.json');
  for (const row of mtg.rows as CoreRow[]) {
    const printings = (mtg.products as Array<Record<string, string>>)
      .filter(product => product.item_id === row.id)
      .map(product => ({
        product_id: product.product_id,
        set_id: `set-${product.set_code.toLowerCase()}`,
        number: product.collector_number,
        extra: {
          promo: false,
          digital: false,
          border: 'black',
          frame: '2015',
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

const nameOf = (row: CoreRow) => list(row.fields.name)[0] as string;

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
        face: 'front',
        game_id: game,
        name,
        type_line: fields.type ?? null,
        rules_text: fields.text || null,
        cost: null,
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
  };
}

const text = (value: string) => new TextEncoder().encode(value);
const json = (value: unknown) => text(JSON.stringify(value) + '\n');

const string = {type: 'BYTE_ARRAY', converted_type: 'UTF8'} as const;
const listOf = (name: string) => [
  {name, repetition_type: 'OPTIONAL', converted_type: 'LIST', num_children: 1},
  {name: 'list', repetition_type: 'REPEATED', num_children: 1},
  {name: 'element', ...string, repetition_type: 'OPTIONAL'},
];
const mapOf = (name: string) => [
  {name, repetition_type: 'OPTIONAL', converted_type: 'MAP', num_children: 1},
  {name: 'key_value', repetition_type: 'REPEATED', num_children: 2},
  {name: 'key', ...string, repetition_type: 'REQUIRED'},
  {name: 'value', ...string, repetition_type: 'OPTIONAL'},
];

type Column = {
  name: string;
  kind: 'string' | 'double' | 'int' | 'bool' | 'date' | 'list' | 'map';
};

/** Writes rows as a Parquet table, with list and map columns as Arrow writes them. */
function parquet(columns: Column[], rows: Fields[]): Uint8Array {
  const schema: Record<string, unknown>[] = [
    {name: 'root', num_children: columns.length},
  ];
  for (const {name, kind} of columns) {
    const optional = {name, repetition_type: 'OPTIONAL'};
    if (kind === 'list') schema.push(...listOf(name));
    else if (kind === 'map') schema.push(...mapOf(name));
    else if (kind === 'string') schema.push({...optional, ...string});
    else if (kind === 'double') schema.push({...optional, type: 'DOUBLE'});
    else if (kind === 'int') schema.push({...optional, type: 'INT32'});
    else if (kind === 'bool') schema.push({...optional, type: 'BOOLEAN'});
    else schema.push({...optional, type: 'INT32', converted_type: 'DATE'});
  }
  const columnData = columns.map(({name, kind}) => ({
    name,
    data: rows.map(row => {
      const value = row[name] ?? null;
      return kind === 'date' && value !== null
        ? new Date(`${value}T00:00:00Z`)
        : value;
    }),
  }));
  // The writer's types say every schema element; the plain records above are those elements.
  return new Uint8Array(
    parquetWriteBuffer({schema: schema as never, columnData}),
  );
}

/** The search dataset's three tables, as a device downloads them. */
function searchTables(all: Card[]) {
  const items = all.map(({game, row}) => {
    const f = row.fields;
    return {
      item_id: row.id,
      game_id: game,
      component: 'card',
      collectible: true,
      name: nameOf(row),
      text: f.text ?? null,
      type: f.type ?? null,
      cost: f.cost ?? null,
      mana_value: f.mana_value ?? null,
      power: f.power ?? null,
      toughness: f.toughness ?? null,
      colors: f.colors ?? null,
      color_identity: f.color_identity ?? null,
      legalities: f.legalities ?? null,
      tags: f.tags ?? [],
      pitch: f.pitch ?? null,
      classes: f.classes ?? null,
    };
  });
  const printings = all.flatMap(({game, row, printings}) => {
    const f = row.fields;
    const shown = printings.length
      ? printings.map(p => ({
          product_id: p.product_id,
          set: p.set_id.slice(4),
          number: p.number,
        }))
      : [{product_id: `${row.id}-only`, set: null, number: '1'}];
    return shown.map(p => ({
      ...p,
      item_id: row.id,
      game_id: game,
      lang: f.lang ?? 'en',
      rarity: f.rarity ?? null,
      finishes: f.finishes ?? ['nonfoil'],
      art_tags: f.art_tags ?? [],
      date: f.date ?? null,
      prices: f.prices ?? null,
    }));
  });
  // Every name an item goes by besides its own, with the words that tell two
  // items of one name apart.
  const names = (['mtg', 'fab'] as const).flatMap(game =>
    (readCore(`fixtures/${game}.json`).names as Array<Record<string, string>>)
      .filter(
        row =>
          row.name !==
            nameOf(all.find(card => card.row.id === row.item_id)!.row) ||
          row.qualifier,
      )
      .map(row => ({
        ...row,
        lang: 'en',
        folded: row.name.toLowerCase(),
        from: 'face',
        game_id: game,
        qualifier: row.qualifier ?? null,
      })),
  );
  return {
    search_items: parquet(
      [
        {name: 'item_id', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'component', kind: 'string'},
        {name: 'collectible', kind: 'bool'},
        {name: 'name', kind: 'string'},
        {name: 'text', kind: 'string'},
        {name: 'type', kind: 'string'},
        {name: 'cost', kind: 'double'},
        {name: 'mana_value', kind: 'double'},
        {name: 'power', kind: 'double'},
        {name: 'toughness', kind: 'double'},
        {name: 'colors', kind: 'list'},
        {name: 'color_identity', kind: 'list'},
        {name: 'legalities', kind: 'map'},
        {name: 'tags', kind: 'list'},
        {name: 'pitch', kind: 'int'},
        {name: 'classes', kind: 'list'},
      ],
      items,
    ),
    search_printings: parquet(
      [
        {name: 'product_id', kind: 'string'},
        {name: 'item_id', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'set', kind: 'string'},
        {name: 'number', kind: 'string'},
        {name: 'lang', kind: 'string'},
        {name: 'rarity', kind: 'string'},
        {name: 'finishes', kind: 'list'},
        {name: 'art_tags', kind: 'list'},
        {name: 'date', kind: 'date'},
        {name: 'prices', kind: 'map'},
      ],
      printings,
    ),
    search_names: parquet(
      [
        {name: 'item_id', kind: 'string'},
        {name: 'lang', kind: 'string'},
        {name: 'name', kind: 'string'},
        {name: 'folded', kind: 'string'},
        {name: 'from', kind: 'string'},
        {name: 'game_id', kind: 'string'},
        {name: 'qualifier', kind: 'string'},
      ],
      names,
    ),
  };
}

/** An event of the metagame, with the lists its players registered and their archetypes. */
export const event = {
  event_id: 'event-fixture-open',
  name: 'Fixture Open',
  format: 'modern',
  date: '2026-11-28',
  players: 8,
};

const decks = [
  {archetype: 'Burn', main: '4 Lightning Bolt\n4 Goblin Guide\n20 Mountain'},
  {
    archetype: 'Burn',
    main: '4 Lightning Bolt\n4 Goblin Guide\n4 Krenko, Mob Boss\n18 Mountain',
  },
  {archetype: 'Burn', main: '4 Lightning Bolt\n22 Mountain'},
  {archetype: 'Elves', main: '4 Llanowar Elves\n20 Forest'},
  {archetype: 'Elves', main: '4 Llanowar Elves\n2 Krenko, Mob Boss\n20 Forest'},
  {archetype: 'Control', main: '4 Counterspell\n20 Island'},
  {archetype: 'Control', main: '4 Counterspell\n2 Twin\n20 Island'},
  {archetype: 'Burn', main: '4 Lightning Bolt\n4 Goblin Guide\n20 Mountain'},
];

function metagame(names: Map<string, string>) {
  const lists = decks.map((deck, at) => ({
    list_id: `list-${at + 1}`,
    event_id: event.event_id,
    kind: 'deck',
    rank: at + 1,
    wins: 7 - at,
    losses: at,
    draws: 0,
    game_id: 'mtg',
  }));
  const archetypes = decks.map((deck, at) => ({
    list_id: `list-${at + 1}`,
    event_id: event.event_id,
    archetype: deck.archetype,
    method: 'fixture',
    method_version: '1',
    game_id: 'mtg',
  }));
  const entries = decks.flatMap((deck, at) =>
    deck.main.split('\n').map((line, number) => {
      const [, qty, name] = /^(\d+) (.+)$/.exec(line)!;
      return {
        list_id: `list-${at + 1}`,
        section: 'main',
        line: number + 1,
        name,
        qty: Number(qty),
        item_id: names.get(name) ?? null,
        game_id: 'mtg',
      };
    }),
  );
  const events = [
    {
      ...event,
      source: 'fixture',
      kind: 'tournament',
      url: 'https://example.com/fixture-open',
      capture_sha256: '0'.repeat(64),
      game_id: 'mtg',
    },
  ];
  return {events, lists, archetypes, entries};
}

const engineBehaviours = new URL(
  '../../../engine/behaviours/mtg/',
  import.meta.url,
);

/** The item whose behaviour the made-up release says executes but is not tested. */
export const untested = 'llanowar-elves';

/**
 * The engine's behaviours for the made-up catalog's Magic cards, each keyed
 * by the item of the same name, as the engine's release script keys them.
 * One is marked as not yet tested, so a list holding it is below the status
 * an experiment asks for.
 */
function behaviourDocuments(all: Card[]) {
  const items = new Map(
    all
      .filter(card => card.game === 'mtg')
      .map(card => [nameOf(card.row), card.row.id]),
  );
  return readdirSync(engineBehaviours)
    .filter(file => file.endsWith('.json') && file !== 'manifest.json')
    .map(file =>
      JSON.parse(readFileSync(new URL(file, engineBehaviours), 'utf8')),
    )
    .filter(document => items.has(document.behaviour.name))
    .map(document => {
      const item_id = items.get(document.behaviour.name)!;
      return {
        ...document,
        item_id,
        status: item_id === untested ? 'executes' : document.status,
      };
    });
}

/** What a made-up Flesh and Blood behaviour of each type adds to its type line. */
const fabNumbers: Record<string, Fields> = {
  hero: {life: 20, intellect: 4},
  action: {cost: '{1}', power: 4, defense: 3},
  'defense reaction': {cost: '{0}', defense: 3},
};

/**
 * Made-up behaviours for the made-up catalog's Flesh and Blood cards, which
 * the engine's own do not name: each written from its row's type line and
 * pitch, with numbers made up for its type.
 */
function fabBehaviourDocuments(all: Card[]) {
  return all
    .filter(card => card.game === 'fab')
    .map(({row}) => {
      const f = row.fields;
      const [line, after = ''] = String(f.type).split(' — ');
      const classes = list(f.classes) as string[];
      const type = line
        .toLowerCase()
        .split(' ')
        .filter(word => !classes.includes(word))
        .join(' ');
      const subtypes = after
        .toLowerCase()
        .split(' ')
        .map(word => word.replace(/[()]/g, ''))
        .filter(Boolean);
      const weapon =
        type === 'weapon'
          ? {
              power: subtypes.includes('2h') ? 4 : 2,
              abilities: [
                {
                  kind: 'activated',
                  cost: {mana: '{2}'},
                  effects: [{attack: {}}],
                  sorcery: true,
                  once_per_turn: true,
                },
              ],
            }
          : {};
      return {
        language_version: '0.2.0',
        item_id: row.id,
        source: 'hand-written',
        status: 'tested',
        behaviour: {
          name: f.name,
          supertypes: classes,
          types: [type],
          ...(subtypes.length ? {subtypes} : {}),
          ...fabNumbers[type],
          ...weapon,
          ...(f.pitch === undefined ? {} : {pitch: f.pitch}),
        },
      };
    });
}

function manifest(dataset: string, version: string) {
  return {
    manifest_version: '2.0.0',
    dataset,
    version,
    channel: 'latest',
    created: day,
    attributions: [
      {
        source: 'riffle',
        text: 'Written for the tests.',
        columns: [],
        used_under: 'test',
      },
    ],
  };
}

/** Returns every object of the bucket, by its key. */
export function bucketObjects(): Map<string, Uint8Array> {
  const objects = new Map<string, Uint8Array>();
  const all = cards();
  const put = (
    dataset: string,
    version: string,
    path: string,
    body: Uint8Array,
  ) => objects.set(`latest/${dataset}/${version}/${path}`, body);

  const catalog = (path: string, body: Uint8Array) =>
    put('catalog', versions.catalog, path, body);
  catalog('manifest.json', json(manifest('catalog', versions.catalog)));
  const setRows = Object.entries(sets).flatMap(([game, rows]) =>
    rows.map(set => ({...set, game_id: game, set_type: 'expansion'})),
  );
  catalog(
    'sets.csv',
    text(
      writeCsv(
        ['set_id', 'game_id', 'code', 'name', 'set_type', 'released_at'],
        setRows,
      ),
    ),
  );
  const items = all.map(card => catalogItem(card));
  for (const item of items) {
    catalog(`items/${item.items[0].item_id}.json`, json(item));
  }
  for (const set of setRows) {
    catalog(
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
    catalog(
      `formats/${path}.json`,
      json(readCore(`format/examples/${example}.json`)),
    );
  }

  // The engine's behaviours, published by the release step for this catalog release.
  const behaviours = (path: string, body: Uint8Array) =>
    put('behaviours', versions.behaviours, path, body);
  behaviours(
    'manifest.json',
    json({
      ...manifest('behaviours', versions.behaviours),
      build_id: '20261202T000000Z-0000000',
      built_from: [
        {
          dataset: 'catalog',
          version: versions.catalog,
          manifest_sha256: createHash('sha256')
            .update(
              objects.get(`latest/catalog/${versions.catalog}/manifest.json`)!,
            )
            .digest('hex'),
        },
      ],
    }),
  );
  for (const document of [
    ...behaviourDocuments(all),
    ...fabBehaviourDocuments(all),
  ]) {
    behaviours(`behaviours/${document.item_id}.json`, json(document));
  }

  put(
    'search',
    versions.search,
    'manifest.json',
    json(manifest('search', versions.search)),
  );
  for (const [table, body] of Object.entries(searchTables(all))) {
    put('search', versions.search, `${table}.parquet`, body);
  }

  const names = new Map(all.map(({row}) => [nameOf(row), row.id]));
  const meta = metagame(names);
  const metagameFile = (path: string, body: Uint8Array) =>
    put('metagame', versions.metagame, path, body);
  metagameFile('manifest.json', json(manifest('metagame', versions.metagame)));
  metagameFile(
    'events.csv',
    text(
      writeCsv(
        [
          'event_id',
          'source',
          'name',
          'format',
          'kind',
          'date',
          'players',
          'game_id',
        ],
        meta.events,
      ),
    ),
  );
  metagameFile(
    `events/${event.event_id}.json`,
    json({events: meta.events, lists: meta.lists, archetypes: meta.archetypes}),
  );
  for (const listRow of meta.lists) {
    const id = listRow.list_id;
    metagameFile(
      `lists/${id}.json`,
      json({
        lists: [listRow],
        entries: meta.entries.filter(entry => entry.list_id === id),
        archetypes: meta.archetypes.filter(row => row.list_id === id),
      }),
    );
  }

  put(
    'recognition',
    versions.recognition,
    'manifest.json',
    json(manifest('recognition', versions.recognition)),
  );
  put(
    'recognition',
    versions.recognition,
    'mtg.index',
    new Uint8Array(
      readFileSync(new URL('recognition/fixture.index', contracts)),
    ),
  );
  put('recognition', versions.recognition, 'fab.index', fabIndex());

  const entry = (dataset: string, version: string) => ({
    version,
    channel: 'latest',
    created: day,
    bytes: 0,
    manifest_url: `latest/${dataset}/${version}/manifest.json`,
    manifest_sha256: '0'.repeat(64),
  });
  objects.set(
    'index.json',
    json({
      index_version: '1.0.0',
      updated: day,
      serial: 7,
      expires: '2099-01-01T00:00:00Z',
      current: Object.fromEntries(
        ['catalog', 'search', 'metagame', 'recognition', 'behaviours'].map(
          dataset => [
            dataset,
            {latest: versions[dataset as keyof typeof versions]},
          ],
        ),
      ),
      datasets: {
        catalog: [
          entry('catalog', versions.catalog),
          {
            ...entry('catalog', versions.withdrawn),
            withdrawn: '2026-12-01T00:00:00Z',
            reason: 'Written for the tests.',
            successor: versions.catalog,
          },
        ],
        search: [entry('search', versions.search)],
        metagame: [entry('metagame', versions.metagame)],
        recognition: [entry('recognition', versions.recognition)],
        behaviours: [entry('behaviours', versions.behaviours)],
      },
    }),
  );
  return objects;
}
