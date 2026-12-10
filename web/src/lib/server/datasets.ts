/**
 * What the data pages say about the published datasets: each one's versions,
 * as the index lists them, and what its served release's manifest says of
 * it: its licence, its sources, and its Croissant description. The sources
 * are read from the manifests, so the pages name every source the releases
 * name, and no other.
 */
import {byNumber} from '../order.ts';
import {readIndex, readJson, type Entry, type Release} from './release.ts';

/** A source whose material a release carries, and the notice it asks for. */
export interface Attribution {
  source: string;
  text: string;
  url?: string;
  /** The `table.column` names whose values come from this source. */
  columns: string[];
  /** The terms or policy the material is used under. */
  used_under: string;
  notices?: string[];
}

/** The licence of Riffle's own contribution to a release. */
export interface Licence {
  spdx: string;
  url: string;
  covers: string;
}

/** The parts of a release's manifest the data pages show. */
export interface Manifest {
  dataset: string;
  version: string;
  created: string;
  license?: Licence;
  attributions?: Attribution[];
  croissant?: string;
  datasheet?: string;
  citation?: string;
  datapackage?: string;
}

/** A dataset's served release, with its entry in the index and its manifest. */
export interface Published {
  release: Release;
  entry: Entry;
  manifest: Manifest;
}

/** Reads what the served release of one dataset says of itself. */
async function publishedOf(
  dataset: string,
  entries: Entry[],
): Promise<Published | undefined> {
  const found = await readJson<Manifest>(dataset, 'manifest.json');
  const entry = entries.find(each => each.version === found?.release.version);
  return found && entry
    ? {release: found.release, entry, manifest: found.data}
    : undefined;
}

/** The served release of every dataset the index makes current, by name. */
export async function published(): Promise<Published[]> {
  const index = await readIndex();
  const found = await Promise.all(
    Object.keys(index?.current ?? {}).map(dataset =>
      publishedOf(dataset, index!.datasets[dataset] ?? []),
    ),
  );
  return found
    .filter(each => each !== undefined)
    .sort((a, b) => a.release.dataset.localeCompare(b.release.dataset));
}

/** A source as the data pages show it: its name, its address, and its notices. */
export interface Source {
  source: string;
  url?: string;
  text: string;
  usedUnder: string;
  notices: string[];
}

/** Reads a manifest's attribution as the data pages show it. */
export const sourceOf = (attribution: Attribution): Source => ({
  source: attribution.source,
  url: attribution.url,
  text: attribution.text,
  usedUnder: attribution.used_under,
  notices: attribution.notices ?? [],
});

/** A source with the datasets whose served release carries it. */
export interface Credited extends Source {
  datasets: string[];
}

/**
 * Lists every source the releases name, once each, with the datasets whose
 * release carries it. A source is described by the first release, by name,
 * that names it.
 */
export function sourcesOf(releases: Published[]): Credited[] {
  const sources = new Map<string, Credited>();
  for (const {manifest} of releases) {
    for (const each of manifest.attributions ?? []) {
      const known = sources.get(each.source);
      if (known) {
        known.datasets.push(manifest.dataset);
      } else {
        sources.set(each.source, {
          ...sourceOf(each),
          datasets: [manifest.dataset],
        });
      }
    }
  }
  return [...sources.values()].sort((a, b) => a.source.localeCompare(b.source));
}

/** The versions of a dataset the index lists, newest first, or nothing for a dataset it does not name. */
export async function versionsOf(
  dataset: string,
): Promise<Entry[] | undefined> {
  const entries = (await readIndex())?.datasets[dataset];
  return entries?.toSorted((a, b) => byNumber(b.version, a.version));
}

/** A file a Croissant document describes. */
interface FileObject {
  name: string;
  contentUrl: string;
  contentSize?: string;
  encodingFormat?: string;
  sha256?: string;
}

/** The parts of a Croissant 1.0 document, as the release step writes one, that schema.org also defines. */
export interface Croissant {
  name: string;
  description?: string;
  license?: string;
  url?: string;
  version?: string;
  datePublished?: string;
  keywords?: string[];
  identifier?: string;
  creator?: Array<{name: string}>;
  distribution?: FileObject[];
}

// The properties of a Croissant dataset that schema.org defines as they are.
const shared = [
  'name',
  'description',
  'license',
  'url',
  'version',
  'datePublished',
  'keywords',
  'identifier',
] as const;

/**
 * Returns the schema.org core of a Croissant document, for a page to embed
 * as JSON-LD: the dataset and its files, without Croissant's own vocabulary
 * of record sets and fields. A file's address is read against `files`, the
 * address of the release's folder, since Croissant names it by its path.
 */
export function schemaOrg(croissant: Croissant, files: string) {
  return {
    '@context': 'https://schema.org',
    '@type': 'Dataset',
    ...Object.fromEntries(
      shared.flatMap(name =>
        croissant[name] === undefined ? [] : [[name, croissant[name]]],
      ),
    ),
    creator: (croissant.creator ?? []).map(({name}) => ({
      '@type': 'Person',
      name,
    })),
    distribution: (croissant.distribution ?? []).map(file => ({
      '@type': 'DataDownload',
      name: file.name,
      contentUrl: new URL(file.contentUrl, files).href,
      contentSize: file.contentSize,
      encodingFormat: file.encodingFormat,
      sha256: file.sha256,
    })),
  };
}

/**
 * Writes a value as the body of a JSON-LD script element. A `<` is escaped,
 * so no text in the value can close the element.
 */
export const jsonLd = (value: unknown) =>
  `<script type="application/ld+json">${JSON.stringify(value).replaceAll('<', '\\u003c')}</script>`;
