/**
 * The releases a playtest reads: the catalog release, and the behaviours
 * release built from it.
 *
 * The server pairs the two before the page is sent. It reads the catalog
 * release the site serves and takes its manifest's SHA-256, then looks for a
 * behaviours release built from that catalog release; when there is none, it
 * pairs the served behaviours release with the catalog release it was built
 * from. One behaviours release holds every game's behaviours, so both games
 * play from the same pair. The browser then fetches the behaviour of each
 * card its lists name, and only those.
 */
import type {Problem} from '../problems.ts';
import {byNumber} from '../order.ts';
import {sha256} from '../sha256.ts';
import type {Built, Paired, Releases} from './types.ts';

/** How the server reads the published releases. */
export interface Published {
  /** The version of a dataset the site serves, if any. */
  served: (dataset: string) => Promise<string | undefined>;
  /** Every version of a dataset the bucket's index lists. */
  versions: (dataset: string) => Promise<string[]>;
  /** The bytes of one version's manifest, or nothing when it cannot be read. */
  manifest: (
    dataset: string,
    version: string,
  ) => Promise<ArrayBuffer | undefined>;
}

/** The releases a playtest reads, or why it can read none. */
export type Pairing = {releases?: Paired; problem?: Problem};

/** A behaviours release's manifest, as far as a playtest reads it. */
interface BehavioursManifest {
  version: string;
  built_from: Built[];
  [field: string]: unknown;
}

// The parts of a behaviours release's manifest the engine reads; the rest,
// such as the list of every file, can be large and is left out.
const read = [
  'dataset',
  'version',
  'channel',
  'created',
  'build_id',
  'built_from',
  'coverage',
];

const unreadable: Problem = {code: 'site.releases_unreadable', params: {}};
const unpaired: Problem = {code: 'site.releases_unpaired', params: {}};

const same = (a: Built, b: Built) =>
  a.dataset === b.dataset &&
  a.version === b.version &&
  a.manifest_sha256 === b.manifest_sha256;

function parsed(
  bytes: ArrayBuffer | undefined,
): BehavioursManifest | undefined {
  try {
    const manifest = bytes && JSON.parse(new TextDecoder().decode(bytes));
    return Array.isArray(manifest?.built_from) ? manifest : undefined;
  } catch {
    return undefined;
  }
}

/** A catalog release by its version and its manifest's SHA-256, when its manifest can be read. */
async function catalogRelease(
  published: Published,
  version: string,
): Promise<Built | undefined> {
  const bytes = await published.manifest('catalog', version);
  return (
    bytes && {dataset: 'catalog', version, manifest_sha256: await sha256(bytes)}
  );
}

function pair(catalog: Built, behaviours: BehavioursManifest): Paired {
  const kept = Object.fromEntries(
    read.flatMap(field =>
      field in behaviours ? [[field, behaviours[field]]] : [],
    ),
  );
  return {
    catalog,
    behaviours: {version: behaviours.version, manifest: JSON.stringify(kept)},
  };
}

/**
 * Pairs the catalog release the site serves with a behaviours release built
 * from it, the served behaviours release first and then the newest; or else
 * the served behaviours release with the catalog release it was built from.
 * With no behaviours release published, there is nothing to pair.
 */
export async function pairReleases(published: Published): Promise<Pairing> {
  const [catalogVersion, servedBehaviours, all] = await Promise.all([
    published.served('catalog'),
    published.served('behaviours'),
    published.versions('behaviours'),
  ]);
  if (!catalogVersion || !servedBehaviours) {
    return {};
  }
  const catalog = await catalogRelease(published, catalogVersion);
  if (!catalog) {
    return {problem: unreadable};
  }
  const order = [
    servedBehaviours,
    ...all
      .filter(version => version !== servedBehaviours)
      .sort((a, b) => byNumber(b, a)),
  ];
  let first: BehavioursManifest | undefined;
  for (const version of order) {
    const manifest = parsed(await published.manifest('behaviours', version));
    first ??= manifest;
    if (manifest?.built_from.some(source => same(source, catalog))) {
      return {releases: pair(catalog, manifest)};
    }
  }
  const source = first?.built_from.find(each => each.dataset === 'catalog');
  if (!first || !source) {
    return {problem: unreadable};
  }
  const theirs = await catalogRelease(published, source.version);
  return theirs && same(theirs, source)
    ? {releases: pair(theirs, first)}
    : {problem: unpaired};
}

/** What the page reads of a pair of releases before it has fetched any behaviour. */
export const readReleases = (paired: Paired): Releases => ({
  ...paired,
  documents: new Map(),
});

/**
 * Fetches the behaviour of each item not yet asked about. An item the
 * release has no document for has no behaviour; any other failure to read a
 * document throws, since the release cannot then be read as published.
 */
export async function fetchDocuments(
  releases: Releases,
  items: string[],
  fetched: typeof fetch = fetch,
): Promise<void> {
  const wanted = [...new Set(items)].filter(
    item => !releases.documents.has(item),
  );
  const texts = await Promise.all(
    wanted.map(async item => {
      const response = await fetched(
        `/data/behaviours/${releases.behaviours.version}/behaviours/${item}.json`,
      );
      if (response.status === 404) {
        return null;
      }
      if (!response.ok) {
        throw new Error(
          `The behaviour of ${item} answered ${response.status}.`,
        );
      }
      return response.text();
    }),
  );
  wanted.forEach((item, at) => releases.documents.set(item, texts[at]));
}
