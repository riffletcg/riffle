/** The core's WebAssembly, loaded under Node as the browser loads it, and the made-up bucket. */
import {readFileSync} from 'node:fs';
import {readParquet, searchData} from '#lib/catalog.ts';
import {core} from '../fixtures/core.ts';
import {bucketObjects, versions} from '../fixtures/release.ts';

export {core};

export const bucket = bucketObjects();

/** Reads one file of the made-up bucket as JSON. */
export function bucketJson(key: string) {
  return JSON.parse(new TextDecoder().decode(bucket.get(key)));
}

const buffer = (bytes: Uint8Array) =>
  bytes.buffer.slice(
    bytes.byteOffset,
    bytes.byteOffset + bytes.byteLength,
  ) as ArrayBuffer;

/** Reads the search dataset's three tables from the made-up bucket. */
export async function fixtureTables() {
  const table = (name: string) =>
    readParquet(
      buffer(bucket.get(`latest/search/${versions.search}/${name}.parquet`)!),
    );
  const [items, printings, names] = await Promise.all(
    ['search_items', 'search_printings', 'search_names'].map(table),
  );
  return {items, printings, names};
}

/** Reads a game's search dataset from the made-up bucket, as a browser does. */
export async function fixtureSearch(game: string) {
  return searchData(core, versions.search, game, await fixtureTables());
}

/** Reads one of the core's contract files. */
export function contract(path: string): string {
  return readFileSync(
    new URL(`../../../core/contracts/${path}`, import.meta.url),
    'utf8',
  );
}
