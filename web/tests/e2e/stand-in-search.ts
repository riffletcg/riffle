/**
 * The service's search route, for the browser tests: the core, run under
 * Node, over one row for each item of the made-up search dataset, answered as
 * the service answers it.
 */
import {parquetReadObjects} from 'hyparquet';
import {core} from '../fixtures/core.ts';
import {bucketObjects, versions} from '../fixtures/release.ts';

const bytes = bucketObjects().get(
  `latest/search/${versions.search}/search_items.parquet`,
)!;
const items = await parquetReadObjects({
  file: bytes.buffer.slice(
    bytes.byteOffset,
    bytes.byteOffset + bytes.byteLength,
  ) as ArrayBuffer,
});

// The columns that say what a row is, rather than anything a search asks about.
const keptApart = new Set(['item_id', 'game_id', 'collectible']);

// The service keeps one row for each item, in the order of the items' ids.
const rowsOf = (game: string) =>
  items
    .filter(item => item.game_id === game)
    .map(item => ({
      id: String(item.item_id),
      fields: Object.fromEntries(
        Object.entries(item).filter(
          ([name, value]) => value !== null && !keptApart.has(name),
        ),
      ),
    }))
    .sort((a, b) => a.id.localeCompare(b.id));

/** Answers `GET /v1/search/{game}/items` as the service does. */
export function standInSearch(game: string, url: URL) {
  const q = url.searchParams.get('q') ?? '';
  const size = Number(url.searchParams.get('page_size') ?? 50);
  const rows = rowsOf(game);
  const found = core.search(game, q, rows as never, versions.search);
  if (found.errors?.length) {
    return {
      status: 422,
      problem: true,
      json: {
        type: 'urn:riffle:problem:search.query_invalid',
        title: 'Words of the service that no page shows',
        status: 422,
        code: 'search.query_invalid',
        errors: found.errors,
      },
    };
  }
  const hits = found.ids.slice(0, size).map(id => ({
    item_id: id,
    name: String(rows.find(row => row.id === id)!.fields.name),
  }));
  return {
    json: {items: hits, release: versions.search, total: found.ids.length},
  };
}
