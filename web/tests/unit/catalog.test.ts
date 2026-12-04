import {readFileSync} from 'node:fs';
import {describe, expect, it} from 'vitest';
import {hits, readParquet, searchData} from '#lib/catalog.ts';
import {versions} from '../fixtures/release.ts';
import {contract, core, fixtureSearch, fixtureTables} from './core.ts';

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
      const found = core.search(
        vector.game,
        vector.query,
        data.rows,
        data.release,
      );
      expect(found.errors ?? []).toEqual(vector.expected.errors ?? []);
      expect(hits(found.ids, data).map(hit => hit.item_id)).toEqual(
        [...(vector.expected.ids ?? [])].sort(),
      );
    },
  );

  it('names each item a search found by the item’s own name', async () => {
    const data = await fixtureSearch('mtg');
    const found = core.search('mtg', '稲妻', data.rows, data.release);
    expect(hits(found.ids, data)).toEqual([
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
          folded: core.fold_name('Goblin Token'),
        },
      ],
    });

    const found = core.search('mtg', 'goblin', data.rows, data.release);
    expect(hits(found.ids, data)).toContainEqual({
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
