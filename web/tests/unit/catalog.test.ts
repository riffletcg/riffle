import {readFileSync} from 'node:fs';
import {parse, TYPE} from '@formatjs/icu-messageformat-parser';
import {describe, expect, it} from 'vitest';
import {found} from '#lib/answer.ts';
import {gameFiles, hits, readParquet, searchData} from '#lib/catalog.ts';
import {games} from '#lib/games.ts';
import {latest} from '#lib/worker.ts';
import search from '../../messages/en/search.json';
import {fieldsOf} from '../../src/routes/[game=game]/search/fields.ts';
import {versions} from '../fixtures/release.ts';
import {bucket, contract, core, fixtureSearch, fixtureTables} from './core.ts';

const vectors = contract('query/vectors.jsonl')
  .split('\n')
  .filter(Boolean)
  .map(line => JSON.parse(line))
  // The made-up bucket holds Magic and Flesh and Blood.
  .filter(vector => ['mtg', 'fab'].includes(vector.game));

describe('search on the device', () => {
  it('reads a table the release step wrote, compressed with Zstandard', async () => {
    const bytes = readFileSync('tests/fixtures/zstd.parquet');
    const rows = await readParquet(
      bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length),
    );
    expect(rows[1]).toEqual({
      item_id: 'lightning-bolt',
      colors: ['R'],
      legalities: {modern: 'legal'},
      mana_value: 1,
    });
  });

  it.each(vectors.map(vector => [vector.name, vector] as const))(
    'answers as the core’s vector says: %s',
    async (_name, vector) => {
      const data = await fixtureSearch(vector.game);
      const found = data.index.search(vector.query);
      expect(found.errors ?? []).toEqual(vector.expected.errors ?? []);
      expect(
        hits(found, data)
          .map(hit => hit.item_id)
          .sort(),
      ).toEqual([...(vector.expected.ids ?? [])].sort());
    },
  );

  it('names each printing by its card id, edition, and art variation, as the release writes them', async () => {
    const data = await fixtureSearch('fab');
    expect(
      data.listProducts
        .filter(product => product.item_id === 'bravo')
        .map(({card_id, edition, art_variation}) => ({
          card_id,
          edition,
          art_variation,
        })),
    ).toEqual([
      {card_id: 'WTR001', edition: 'alpha', art_variation: undefined},
      {card_id: 'WTR001', edition: 'unlimited', art_variation: undefined},
    ]);
  });

  it('names each item a search found by the item’s own name', async () => {
    const data = await fixtureSearch('mtg');
    const found = data.index.search('稲妻');
    expect(hits(found, data)).toEqual([
      {item_id: 'lightning-bolt', name: 'Lightning Bolt'},
    ]);
  });

  it('finds a token by search, but never matches a list line to it', async () => {
    // A made-up token, printed like Lightning Bolt but not collectible.
    const {items, printings, names} = await fixtureTables();
    const like = <T extends {item_id?: unknown}>(rows: T[]) =>
      rows.find(row => row.item_id === 'lightning-bolt')!;
    const token = {item_id: 'goblin-token'};
    const data = searchData(core, versions.search, 'mtg', {
      items: [
        ...items,
        {...like(items), ...token, name: 'Goblin Token', collectible: false},
      ],
      printings: [
        ...printings,
        {...like(printings), ...token, product_id: 'goblin-token-1'},
      ],
      names: [
        ...names,
        {
          ...like(names),
          ...token,
          name: 'Goblin Token',
          folded: core.fold_name('Goblin Token').text,
        },
      ],
    });

    const found = data.index.search('goblin');
    expect(hits(found, data)).toContainEqual({
      item_id: 'goblin-token',
      name: 'Goblin Token',
    });
    const resolved = core.resolve_list(
      core.parse_list('mtg', '1 Goblin Token\n1 Lightning Bolt'),
      data.listNames,
      data.listProducts,
      data.release,
    );
    expect(resolved.entries.map(entry => entry.item_id ?? null)).toEqual([
      null,
      'lightning-bolt',
    ]);
  });
});

describe('the order of a search’s answer', () => {
  it('orders items of the name asked for by their ids', async () => {
    const data = await fixtureSearch('mtg');
    const found = data.index.search('twin');
    expect(found.asked).toBe('twin');
    expect(hits(found, data).map(hit => hit.item_id)).toEqual([
      'twin-a',
      'twin-b',
    ]);
  });

  it('never follows the order of the ids', async () => {
    const data = await fixtureSearch('mtg');
    const found = data.index.search('t:artifact');
    const names = hits(found, data).map(hit => hit.name.toLowerCase());
    expect(names.length).toBeGreaterThan(1);
    expect(names).toEqual([...names].sort());
  });
});

describe('what a card found says of the printings matched', () => {
  it('gives each currency’s lowest price as the release writes it, without a finish', () => {
    const card = found('x', 'X', [
      {set: 'lea', prices: {usd: '1.50', usd_foil: '0.10', eur: '2.0'}},
      {set: 'leb', prices: {usd: '0.50', eur: '0'}},
      {set: 'lea', prices: {usd: '0.5'}},
    ]);
    expect(card).toMatchObject({
      sets: ['LEA', 'LEB'],
      prices: {usd: '0.50', eur: '2.0'},
    });
  });
});

describe('a search answered on the device', () => {
  it('keeps only the latest answer when two searches finish out of order', async () => {
    const answers = new Map<string, () => void>();
    const ask = latest(
      (q: string) => new Promise<string>(done => answers.set(q, () => done(q))),
    );
    const first = ask('bolt');
    const second = ask('lightning bolt');
    answers.get('lightning bolt')!();
    answers.get('bolt')!();
    expect(await second).toBe('lightning bolt');
    expect(await first).toBeUndefined();
  });

  it('drops an earlier search that fails after a later one was asked', async () => {
    const ask = latest((q: string) =>
      q === 'old' ? Promise.reject(new Error('lost')) : Promise.resolve(q),
    );
    const old = ask('old');
    expect(await ask('new')).toBe('new');
    expect(await old).toBeUndefined();
  });

  it('reads the whole table where the release does not split it by game', () => {
    const tables = ['search_items', 'search_printings', 'search_names'].map(
      table => ({table, path: `${table}.parquet`}),
    );
    expect(gameFiles(tables, 'mtg')).toEqual(
      tables.map(({path}) => ({paths: [path], filtered: true})),
    );
  });

  it('reads only the game’s own files where the release splits a table by game', () => {
    const tables = ['mtg', 'fab'].map(game => ({
      table: 'search_items',
      path: `search_items/game_id=${game}/part-0.parquet`,
    }));
    expect(gameFiles(tables, 'fab')[0]).toEqual({
      paths: ['search_items/game_id=fab/part-0.parquet'],
      filtered: false,
    });
  });

  it('reads only a game’s rows of a whole table', async () => {
    const bytes = bucket.get(
      `latest/search/${versions.search}/search_items.parquet`,
    )!;
    const rows = await readParquet(
      bytes.buffer.slice(
        bytes.byteOffset,
        bytes.byteOffset + bytes.byteLength,
      ) as ArrayBuffer,
      'fab',
    );
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.every(row => row.game_id === 'fab')).toBe(true);
  });
});

describe('the page that explains the search language', () => {
  /** The options of a message that selects by one value. */
  const options = (message: string) => {
    const [element] = parse(message);
    return element.type === TYPE.select ? Object.keys(element.options) : [];
  };

  it.each(Object.keys(games))('names every field of %s in words', game => {
    const named = options(search['search.field']);
    for (const field of fieldsOf(game)) {
      expect(named).toContain(field.names[0]);
    }
  });

  it.each(Object.keys(games))(
    'words every way a field of %s compares',
    game => {
      const worded = options(search['search.kind']);
      for (const field of fieldsOf(game)) {
        expect(worded).toContain(field.kind);
      }
    },
  );
});
