/**
 * A game's search dataset, as a device downloads it and the core reads it.
 *
 * The dataset's three tables are Parquet files. The core joins their rows
 * into the rows its search evaluates, one for each printing, with the
 * printing's fields and its item's under the names the search language uses;
 * the names a list line is matched by; and the printings a set and number is
 * matched by. Every device joins them the same way.
 */
import {decompress} from 'fzstd';
import {parquetReadObjects} from 'hyparquet';
import type {NameRow, ProductRow, Row, TableRow, Value} from 'riffle-core';
import {loadCore, type Core} from './core.ts';

/** One row of a Parquet table, by column. */
type ParquetRow = {[column: string]: unknown};

export interface SearchData {
  /** The release the rows were read from. */
  release: string;
  rows: Row[];
  names: NameRow[];
  products: ProductRow[];
  /** The names a list line is matched by: only those of items a list can be built from. */
  listNames: NameRow[];
  /** The printings a list line is matched by: only those of items a list can be built from. */
  listProducts: ProductRow[];
  /** The item each printing is a printing of. */
  itemOf: Map<string, string>;
  /** Each item's own name. */
  itemNames: Map<string, string>;
  /** One row for each item, with its first printing's fields, as a format check reads it. */
  itemRows: Map<string, Row>;
}

/** How many items a page of results shows, on the server and on the device alike. */
export const shownAtMost = 100;

/** One item a search matched. */
export interface Hit {
  item_id: string;
  name: string;
}

const compressors = {
  ZSTD: (input: Uint8Array, length: number) =>
    decompress(input, new Uint8Array(length)),
};

/** Reads a Parquet table's rows. */
export function readParquet(file: ArrayBuffer): Promise<ParquetRow[]> {
  return parquetReadObjects({file, compressors});
}

/**
 * Returns a value as the core reads a column: a day as its date, a whole
 * number as a number. A missing value is left out.
 */
function plain(value: unknown): Value | undefined {
  if (value instanceof Date) {
    return value.toISOString().slice(0, 10);
  }
  if (typeof value === 'bigint') {
    return Number(value);
  }
  if (value === null) {
    return undefined;
  }
  return value as Value;
}

/** Returns a Parquet row as the core takes a table's row. */
function tableRow(row: ParquetRow): TableRow {
  const columns: Record<string, Value> = {};
  for (const [name, value] of Object.entries(row)) {
    const read = plain(value);
    if (read !== undefined) {
      columns[name] = read;
    }
  }
  return {columns};
}

/** Builds what a device searches and matches with from the three tables' rows. */
export function searchData(
  core: Core,
  release: string,
  game: string,
  tables: {items: ParquetRow[]; printings: ParquetRow[]; names: ParquetRow[]},
): SearchData {
  const {rows, names, products, collectible} = core.search_dataset(
    game,
    release,
    tables.items.map(tableRow),
    tables.printings.map(tableRow),
    tables.names.map(tableRow),
  );
  const itemOf = new Map(products.map(p => [p.product_id, p.item_id]));
  const fieldsOf = new Map(rows.map(row => [row.id, row.fields]));
  const itemRows = new Map<string, Row>();
  for (const {product_id, item_id} of products) {
    if (!itemRows.has(item_id)) {
      itemRows.set(item_id, {id: item_id, fields: fieldsOf.get(product_id)!});
    }
  }
  // An item's own name comes before every other name it goes by.
  const itemNames = new Map<string, string>();
  for (const {item_id, name} of names) {
    if (!itemNames.has(item_id)) {
      itemNames.set(item_id, name);
    }
  }
  // A list is built only from collectible items, so a token is found by search but never by a list line.
  const listed = new Set(collectible);
  return {
    release,
    rows,
    names,
    products,
    listNames: names.filter(name => listed.has(name.item_id)),
    listProducts: products.filter(product => listed.has(product.item_id)),
    itemOf,
    itemNames,
    itemRows,
  };
}

/**
 * Turns the printings a search matched into the items they are printings of,
 * each once, in the order of their ids, as the service lists them.
 */
export function hits(ids: readonly string[], data: SearchData): Hit[] {
  const items = new Set(ids.map(id => data.itemOf.get(id) ?? id));
  return [...items].sort().map(item_id => ({
    item_id,
    name: data.itemNames.get(item_id) ?? item_id,
  }));
}

const tables = new Map<string, Promise<ParquetRow[][]>>();
const loaded = new Map<string, Promise<SearchData>>();

/** Downloads the search dataset's three tables from the site, once for each release. */
function loadTables(release: string): Promise<ParquetRow[][]> {
  if (!tables.has(release)) {
    const table = async (name: string) => {
      const response = await fetch(`/data/search/${release}/${name}.parquet`);
      if (!response.ok) {
        throw new Error(`The search dataset's ${name} could not be read.`);
      }
      return readParquet(await response.arrayBuffer());
    };
    tables.set(
      release,
      Promise.all(
        ['search_items', 'search_printings', 'search_names'].map(table),
      ),
    );
  }
  return tables.get(release)!;
}

/** A game's search dataset, as this device downloaded it. */
export function loadSearchData(
  game: string,
  release: string,
): Promise<SearchData> {
  const key = `${release}/${game}`;
  if (!loaded.has(key)) {
    loaded.set(
      key,
      Promise.all([loadCore(), loadTables(release)]).then(
        ([core, [items, printings, names]]) =>
          searchData(core, release, game, {items, printings, names}),
      ),
    );
  }
  return loaded.get(key)!;
}
