/**
 * The published datasets, read from the bucket they are published to.
 *
 * The bucket's signed `index.json` names every version of every dataset and
 * which is current. A page is built from the release the index makes current;
 * when that release cannot be read, the one before it is served instead. A
 * version that was withdrawn is never served, and the index names what
 * replaces it. An index past its `expires` time is still read, and its data
 * still served, but marked stale. Nothing here asks the service: with the
 * service stopped, every page built from a release still answers.
 */
import {env, type StoredBody, type StoredObject} from 'cloudflare:workers';
import {parquetReadObjects, type AsyncBuffer} from 'hyparquet';
import {compressors} from '../catalog.ts';
import {readCsv} from '../csv.ts';
import {byNumber} from '../order.ts';

/** The channel every reader is served from. */
const channel = 'latest';

/** One version of one dataset, as the index lists it. */
export interface Entry {
  version: string;
  channel: string;
  /** When the version was made, as an ISO 8601 time. */
  created: string;
  /** The size of the version's files together. */
  bytes: number;
  manifest_url: string;
  withdrawn?: string;
  reason?: string;
  successor?: string;
}

export interface Index {
  serial: number;
  expires: string;
  current: Record<string, Partial<Record<string, string>>>;
  datasets: Record<string, Entry[]>;
}

/** A release that can be read: its dataset, its version, and its folder in the bucket. */
export interface Release {
  dataset: string;
  version: string;
  folder: string;
}

/**
 * A file of a release, or why it cannot be had. The file comes without its
 * body when the reader holds its version already, and as its size alone when
 * the reader asked for a part it does not have.
 */
export type Found =
  | {object: StoredBody | StoredObject; release: Release}
  | {unsatisfiable: StoredObject}
  | {withdrawn: Entry}
  | {missing: true};

// The index is read again after this long, so a new release is served soon
// after it is published.
const freshFor = 60_000;

let kept: {index: Index; at: number} | undefined;
let highestSerial = 0;
const served = new Map<string, Release>();
const tables = new Map<string, Promise<Record<string, string>[]>>();

function bucket() {
  if (!env.DATA) {
    throw new Error('The Worker has no bucket bound as DATA.');
  }
  return env.DATA;
}

/** Forgets what was read, as a new Worker would. */
export function forget() {
  kept = undefined;
  highestSerial = 0;
  served.clear();
  tables.clear();
}

/**
 * Reads the bucket's index. An index whose serial is lower than one already
 * read is an old copy served again, and the newer one is kept instead.
 */
export async function readIndex(now = Date.now()): Promise<Index | undefined> {
  if (kept && now - kept.at < freshFor) {
    return kept.index;
  }
  const object = await bucket().get('index.json');
  const index = object ? (JSON.parse(await object.text()) as Index) : undefined;
  if (index && index.serial >= highestSerial) {
    if (index.serial > highestSerial) {
      served.clear();
    }
    highestSerial = index.serial;
    kept = {index, at: now};
  }
  return kept?.index;
}

/**
 * Says whether an index has passed its `expires` time, or names none that
 * can be read: what it makes current may have been replaced since.
 */
export const expired = (index: Index, now = Date.now()) =>
  !(Date.parse(index.expires) > now);

function folderOf(entry: Entry): string {
  return entry.manifest_url.slice(0, entry.manifest_url.lastIndexOf('/') + 1);
}

/** The versions of a dataset a reader may be served, the current one first. */
function servable(index: Index, dataset: string): Entry[] {
  const entries = (index.datasets[dataset] ?? []).filter(
    entry => entry.channel === channel && !entry.withdrawn,
  );
  const current = index.current[dataset]?.[channel];
  return entries.sort((a, b) =>
    a.version === current
      ? -1
      : b.version === current
        ? 1
        : byNumber(b.version, a.version),
  );
}

/**
 * Returns the release of a dataset that pages are built from: the current
 * one, or, when its manifest cannot be read, the newest one before it that
 * can.
 */
export async function release(dataset: string): Promise<Release | undefined> {
  const index = await readIndex();
  if (!index) {
    return undefined;
  }
  const known = served.get(dataset);
  if (known) {
    return known;
  }
  for (const entry of servable(index, dataset)) {
    const folder = folderOf(entry);
    if (await bucket().get(`${folder}manifest.json`)) {
      const found = {dataset, version: entry.version, folder};
      served.set(dataset, found);
      return found;
    }
  }
  return undefined;
}

/**
 * Names the release each dataset of the index is served from, and says
 * whether the index has expired: all that a page built from releases depends
 * on.
 */
export async function servedReleases(
  now = Date.now(),
): Promise<{releases: Release[]; stale: boolean}> {
  const index = await readIndex(now);
  if (!index) {
    return {releases: [], stale: false};
  }
  const releases = await Promise.all(Object.keys(index.current).map(release));
  return {
    releases: releases.filter(found => found !== undefined),
    stale: expired(index, now),
  };
}

/** Reads one JSON file of a dataset's served release, or nothing when it has none. */
export async function readJson<T>(
  dataset: string,
  path: string,
): Promise<{data: T; release: Release} | undefined> {
  const found = await release(dataset);
  const object = found && (await bucket().get(found.folder + path));
  return object
    ? {data: JSON.parse(await object.text()) as T, release: found!}
    : undefined;
}

/**
 * Reads one flat table of a dataset's served release from its CSV file, once
 * for each release.
 */
export async function readTable(
  dataset: string,
  table: string,
): Promise<{rows: Record<string, string>[]; release: Release} | undefined> {
  const found = await release(dataset);
  if (!found) {
    return undefined;
  }
  const key = `${found.folder}${table}.csv`;
  if (!tables.has(key)) {
    tables.set(
      key,
      bucket()
        .get(key)
        .then(async object => (object ? readCsv(await object.text()) : [])),
    );
  }
  return {rows: await tables.get(key)!, release: found};
}

/** Reads a part of a bucket's object, as Parquet's reader asks for one. */
function inParts(key: string, size: number): AsyncBuffer {
  return {
    byteLength: size,
    async slice(start, end = size) {
      const range = new Headers({range: `bytes=${start}-${end - 1}`});
      const object = await bucket().get(key, {range});
      if (!object || !('body' in object)) {
        throw new Error(`The bucket did not give ${key} back.`);
      }
      return new Response(object.body).arrayBuffer();
    },
  };
}

/** Which rows of a Parquet table to read, by their columns' values. */
export type RowFilter = Parameters<typeof parquetReadObjects>[0]['filter'];

/**
 * Reads some columns of a table of a dataset's served release, from the
 * Parquet file every release holds whatever the table's size, or nothing
 * when the release or its table cannot be read. The file is read in parts,
 * so only the columns asked for are downloaded, and only the rows a filter
 * keeps are returned; a column the filter reads must be among those asked.
 */
export async function readColumns(
  dataset: string,
  table: string,
  columns: string[],
  filter?: RowFilter,
) {
  const found = await release(dataset);
  if (!found) {
    return undefined;
  }
  const key = `${found.folder}${table}.parquet`;
  const object = await bucket().head(key);
  if (!object) {
    return undefined;
  }
  const rows = await parquetReadObjects({
    file: inParts(key, object.size),
    columns,
    filter,
    compressors,
  });
  return {rows, release: found};
}

/** Names the files under a folder of a dataset's served release. */
export async function listFiles(dataset: string, prefix: string) {
  const found = await release(dataset);
  if (!found) {
    return {files: [], release: undefined};
  }
  const listed = await bucket().list({prefix: found.folder + prefix});
  return {
    files: listed.objects.map(object => object.key.slice(found.folder.length)),
    release: found,
  };
}

/**
 * Finds one file of one version of a dataset, as a reader asked for it by its
 * version: the part its `Range` names, and only if it lacks the version its
 * `If-None-Match` names.
 */
export async function releaseFile(
  dataset: string,
  version: string,
  path: string,
  asked = new Headers(),
): Promise<Found> {
  const index = await readIndex();
  const entry = index?.datasets[dataset]?.find(
    entry => entry.version === version && entry.channel === channel,
  );
  if (!entry) {
    return {missing: true};
  }
  if (entry.withdrawn) {
    return {withdrawn: entry};
  }
  const key = folderOf(entry) + path;
  const conditions = new Headers();
  const held = asked.get('if-none-match');
  if (held !== null) {
    conditions.set('if-none-match', held);
  }
  let object;
  try {
    object = await bucket().get(key, {range: asked, onlyIf: conditions});
  } catch (refused) {
    // The bucket refuses a part that starts past the object's end.
    const whole = asked.has('range') && (await bucket().head(key));
    if (!whole) {
      throw refused;
    }
    return {unsatisfiable: whole};
  }
  return object
    ? {object, release: {dataset, version, folder: folderOf(entry)}}
    : {missing: true};
}

/** The header that names the release an answer was built from. */
export function releaseHeader(...releases: Array<Release | undefined>) {
  return {
    'X-Riffle-Release': releases
      .filter(release => release !== undefined)
      .map(release => `${release.dataset}/${release.version}`)
      .join(', '),
  };
}
