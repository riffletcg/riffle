/**
 * A game's search dataset, as a device downloads it and the core reads it,
 * and the searches answered over it.
 *
 * The dataset's three tables are Parquet files. The core joins their rows
 * into the rows its search evaluates, one for each printing, with the
 * printing's fields and its item's under the names the search language uses;
 * the names a list line is matched by; and the printings a set and number is
 * matched by. Every device joins them the same way.
 *
 * The search page asks the core's worker (`core.worker.ts`) to search, so the
 * dataset is downloaded, joined, and searched there, off the page, once for
 * each release and game.
 */
import {decompress} from 'fzstd';
import {parquetReadObjects} from 'hyparquet';
import type {
  Matches,
  NameRow,
  ProductRow,
  QueryError,
  Row,
  SearchIndex,
  TableRow,
  Value,
} from 'riffle-core';
import {found, type Found, type Hit} from './answer.ts';
import {loadCore, type Core} from './core.ts';

/** One row of a Parquet table, by column. */
type ParquetRow = {[column: string]: unknown};

export interface SearchData {
  /** The game the rows are of. */
  game: string;
  /** The release the rows were read from. */
  release: string;
  /**
   * The rows made ready once to be searched many times. It lives in the
   * core's memory, so it never leaves the script that made it, and is freed
   * when its game's release is replaced.
   */
  index: SearchIndex;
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
  /** Each printing's fields, by its id. */
  fieldsOf: Map<string, Row['fields']>;
}

/** How many items a page of results shows, on the server and on the device alike: the most the service gives at once. */
export const shownAtMost = 100;

/**
 * The longest search text the service reads, in characters (the service's
 * `QUERY_LENGTH_MOST`). The search fields take no more, so the device and
 * the service answer the same text.
 */
export const longestSearch = 500;

/** A page of the cards a search found, or the core's reasons it could not read the search. */
export interface Answer {
  hits: Found[];
  /** How many cards the search found in all. */
  total: number;
  errors: QueryError[];
  /** The nearest name a card has, to offer as "Did you mean", when a search for a name found nothing. */
  suggestion?: string;
}

/** What the page asks the worker to search: a game's search text over one release, from a place in the answer. */
export interface Asked {
  game: string;
  release: string;
  q: string;
  /** How many of the answer's cards come before this page. */
  from?: number;
}

/** Why a search could not be answered on the device: its cards could not be downloaded. */
export interface Unanswered {
  unloaded: true;
}

/** The decompressors a release's Parquet tables need: they are compressed with Zstandard. */
export const compressors = {
  ZSTD: (input: Uint8Array, length: number) =>
    decompress(input, new Uint8Array(length)),
};

/** Reads a Parquet table's rows: all of them, or only a game's. */
export function readParquet(
  file: ArrayBuffer,
  game?: string,
): Promise<ParquetRow[]> {
  return parquetReadObjects({
    file,
    compressors,
    ...(game ? {filter: {game_id: {$eq: game}}} : {}),
  });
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

/**
 * Builds what a device searches and matches with from the three tables' rows.
 * The core joins the tables into its index, and gives the joined dataset back
 * once, so the rows cross into the core once, as tables, and out once.
 */
export function searchData(
  core: Core,
  release: string,
  game: string,
  tables: {items: ParquetRow[]; printings: ParquetRow[]; names: ParquetRow[]},
): SearchData {
  const index = core.SearchIndex.from_tables(
    game,
    release,
    tables.items.map(tableRow),
    tables.printings.map(tableRow),
    tables.names.map(tableRow),
  );
  const {rows, names, products, collectible} = index.dataset();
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
    game,
    release,
    index,
    names,
    products,
    listNames: names.filter(name => listed.has(name.item_id)),
    listProducts: products.filter(product => listed.has(product.item_id)),
    itemOf,
    itemNames,
    itemRows,
    fieldsOf,
  };
}

/** The items a search's matched printings are printings of, in the service's order, each with its name and the printings matched. */
function itemsMatched(matched: Matches, data: SearchData) {
  const printings = new Map<string, string[]>();
  for (const id of matched.ids) {
    const item = data.itemOf.get(id) ?? id;
    printings.set(item, [...(printings.get(item) ?? []), id]);
  }
  return data.index
    .order_items(matched.asked, matched.ids)
    .ids.map(item_id => ({
      item_id,
      name: data.itemNames.get(item_id) ?? item_id,
      printings: printings.get(item_id) ?? [],
    }));
}

/** Turns the printings a search matched into the items they are printings of, each once, in the service's order. */
export function hits(matched: Matches, data: SearchData): Hit[] {
  return itemsMatched(matched, data).map(({item_id, name}) => ({
    item_id,
    name,
  }));
}

/** A table of the search dataset, as the release's manifest lists its files. */
interface TableFile {
  table: string;
  path: string;
}

const tableNames = ['search_items', 'search_printings', 'search_names'];

/**
 * The files each of the dataset's three tables holds a game's rows in: the
 * game's own, where the release splits a table by game into `game_id=`
 * folders, and the whole table where it does not.
 */
export function gameFiles(tables: readonly TableFile[], game: string) {
  return tableNames.map(name => {
    const paths = tables.filter(each => each.table === name).map(e => e.path);
    const split = paths.some(path => /(^|\/)game_id=/.test(path));
    return {
      paths: split
        ? paths.filter(path => path.split('/').includes(`game_id=${game}`))
        : paths,
      // A game's own file holds only its rows; a whole table, every game's.
      filtered: !split,
    };
  });
}

/** Thrown when a file of the dataset cannot be downloaded. */
class Unloaded extends Error {}

/**
 * Keeps what a key made, so it is made once; what failed is forgotten, so
 * the next caller tries again.
 */
function once<T>(
  kept: Map<string, Promise<T>>,
  key: string,
  make: () => Promise<T>,
): Promise<T> {
  if (!kept.has(key)) {
    const made = make();
    kept.set(key, made);
    made.catch(() => kept.delete(key));
  }
  return kept.get(key)!;
}

const downloads = new Map<string, Promise<ArrayBuffer>>();
const loaded = new Map<string, Promise<SearchData>>();

/** Downloads one file of a release of the search dataset from the site, once. */
function download(release: string, path: string): Promise<ArrayBuffer> {
  return once(downloads, `${release}/${path}`, async () => {
    const response = await fetch(`/data/search/${release}/${path}`).catch(
      () => undefined,
    );
    if (!response?.ok) {
      throw new Unloaded(`The search dataset's ${path} could not be read.`);
    }
    return response.arrayBuffer();
  });
}

/** Reads a game's rows of the three tables, from the files the release's manifest lists. */
async function loadTables(release: string, game: string) {
  const manifest = JSON.parse(
    new TextDecoder().decode(await download(release, 'manifest.json')),
  ) as {tables: TableFile[]};
  return Promise.all(
    gameFiles(manifest.tables, game).map(async ({paths, filtered}) => {
      const read = await Promise.all(
        paths.map(async path =>
          readParquet(
            await download(release, path),
            filtered ? game : undefined,
          ),
        ),
      );
      return read.flat();
    }),
  );
}

/**
 * A game's search dataset, as this device downloaded it. A game's dataset of
 * another release is let go of, and its index freed.
 */
export function loadSearchData(
  game: string,
  release: string,
): Promise<SearchData> {
  const key = `${release}/${game}`;
  for (const [held, data] of loaded) {
    if (held !== key && held.endsWith(`/${game}`)) {
      loaded.delete(held);
      data.then(old => old.index.free()).catch(() => {});
    }
  }
  return once(loaded, key, async () => {
    const [core, [items, printings, names]] = await Promise.all([
      loadCore(),
      loadTables(release, game),
    ]);
    return searchData(core, release, game, {items, printings, names});
  });
}

// The worker keeps the last search's items, so the next page of it is not searched again.
let last:
  | {key: string; items: ReturnType<typeof itemsMatched>; suggestion?: string}
  | undefined;

/**
 * Answers a search on this device, over the game's search dataset: a page of
 * the cards found, in the service's order, each with its details.
 */
export async function searchItems({
  game,
  release,
  q,
  from = 0,
}: Asked): Promise<Answer | Unanswered> {
  let data: SearchData;
  try {
    data = await loadSearchData(game, release);
  } catch (error) {
    if (error instanceof Unloaded) {
      return {unloaded: true};
    }
    throw error;
  }
  const text = q.trim();
  const key = `${release}/${game}/${text}`;
  if (last?.key !== key) {
    const matched = data.index.search(text);
    if (matched.errors?.length) {
      return {hits: [], total: 0, errors: matched.errors};
    }
    last = {
      key,
      items: itemsMatched(matched, data),
      suggestion: matched.suggestion,
    };
  }
  const {items, suggestion} = last;
  return {
    hits: items
      .slice(from, from + shownAtMost)
      .map(({item_id, name, printings}) =>
        found(
          item_id,
          name,
          printings.map(id => data.fieldsOf.get(id) ?? {}),
        ),
      ),
    total: items.length,
    errors: [],
    suggestion,
  };
}

/**
 * Checks search text as it is typed, and starts downloading the game's
 * search dataset, so the search is ready when it is asked.
 */
export async function checkSearch(
  game: string,
  release: string,
  q: string,
): Promise<QueryError[]> {
  loadSearchData(game, release).catch(() => {});
  const core = await loadCore();
  return core.check_query(game, q.trim()).errors ?? [];
}

/** What a page that matches list lines in the worker keeps of a game's search dataset: all of it but the core's index and the search rows. */
export type ListData = Pick<
  SearchData,
  'game' | 'release' | 'listNames' | 'listProducts' | 'itemNames' | 'itemRows'
>;

/** Reads a game's search dataset in the worker, and gives a page what it matches list lines with. */
async function listData(game: string, release: string): Promise<ListData> {
  const {listNames, listProducts, itemNames, itemRows} = await loadSearchData(
    game,
    release,
  );
  return {game, release, listNames, listProducts, itemNames, itemRows};
}

/** What the page asks the core's worker besides the core's own functions. */
export const deviceCalls = {searchItems, checkSearch, listData};
