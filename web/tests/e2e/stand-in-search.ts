/**
 * The service's search route, for the browser tests: the core, run under
 * Node, over one row for each item of the made-up search dataset, answered as
 * the service answers it, in its order, a page at a time.
 */
import {parquetReadObjects} from 'hyparquet';
import type {Row} from 'riffle-core';
import {found} from '#lib/answer.ts';
import {core} from '../fixtures/core.ts';
import {bucketObjects, versions} from '../fixtures/release.ts';

const read = async (table: string) => {
  const bytes = bucketObjects().get(
    `latest/search/${versions.search}/${table}.parquet`,
  )!;
  return parquetReadObjects({
    file: bytes.buffer.slice(
      bytes.byteOffset,
      bytes.byteOffset + bytes.byteLength,
    ) as ArrayBuffer,
  });
};
const items = await read('search_items');
const printings = await read('search_printings');

// The columns that say what a row is, rather than anything a search asks about.
const keptApart = new Set(['item_id', 'game_id', 'collectible']);

// The service keeps one row for each item.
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
    }));

// The longest search text the service reads, and the most a page holds.
const longest = 500;
const pageMost = 100;

/** Writes a hit's id as the token that asks for the page after it. */
const token = (id: string) => Buffer.from(id).toString('base64url');

/** The service's refusal of a request, as a problem document. */
const refusal = (code: string, more: Record<string, unknown>) => ({
  status: 422,
  problem: true,
  json: {
    type: `urn:riffle:problem:${code}`,
    title: 'Words of the service that no page shows',
    status: 422,
    code,
    ...more,
  },
});

/** An item's printings, each with the item's fields, as the service's rows have them. */
const printingsOf = (item: string, fields: Row['fields']) =>
  printings
    .filter(printing => printing.item_id === item)
    .map(printing => ({...fields, ...printing}) as Row['fields']);

/** Answers `GET /v1/search/{game}/items` as the service does. */
export function standInSearch(game: string, url: URL) {
  const q = (url.searchParams.get('q') ?? '').trim();
  const size = Math.min(
    Number(url.searchParams.get('page_size') ?? 50),
    pageMost,
  );
  const after = url.searchParams.get('page_token');
  if (!q || [...q].length > longest) {
    return refusal('request.field_malformed', {
      params: {field: 'q', length_most: longest},
    });
  }
  const rows = rowsOf(game);
  const matched = core.search(game, q, rows as never, versions.search);
  if (matched.errors?.length) {
    return refusal('search.query_invalid', {errors: matched.errors});
  }
  const fieldsOf = (id: string) => rows.find(row => row.id === id)!.fields;
  const {ids} = core.order_items(
    matched.asked,
    matched.ids.map(id => ({id, name: String(fieldsOf(id).name)})),
  );
  const start = after ? ids.findIndex(id => token(id) === after) + 1 : 0;
  const shown = ids.slice(start, start + size);
  const more = start + size < ids.length;
  return {
    json: {
      items: shown.map(id => {
        const fields = fieldsOf(id);
        return found(id, String(fields.name), printingsOf(id, fields));
      }),
      release: versions.search,
      total: ids.length,
      next_page_token: more ? token(shown.at(-1)!) : null,
    },
  };
}
