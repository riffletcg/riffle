import {error} from '@sveltejs/kit';
import {
  jsonLd,
  schemaOrg,
  sourceOf,
  versionsOf,
  type Croissant,
  type Manifest,
} from '#lib/server/datasets.ts';
import {served} from '#lib/server/pages.ts';
import {readJson} from '#lib/server/release.ts';
import {site} from '#lib/site.ts';
import type {PageServerLoadEvent} from './$types';

// The descriptors a release carries beside its manifest, by the manifest's field that names each.
const descriptors = [
  'datasheet',
  'citation',
  'croissant',
  'datapackage',
] as const;

/**
 * Reads a release's Croissant document, where it has one: its summary, and
 * its schema.org core as JSON-LD, with each file's address on this site.
 */
async function describedBy(manifest: Manifest) {
  const croissant =
    manifest.croissant &&
    (await readJson<Croissant>(manifest.dataset, manifest.croissant))?.data;
  return croissant
    ? {
        description: croissant.description,
        jsonLd: jsonLd(
          schemaOrg(
            croissant,
            `${site.origin}/data/${manifest.dataset}/${manifest.version}/`,
          ),
        ),
      }
    : {};
}

/**
 * Describes one dataset: every version the index lists, and, from the
 * release being served, its licence, its sources, its descriptors, and the
 * schema.org core of its Croissant document as JSON-LD.
 */
export async function load(event: PageServerLoadEvent) {
  const {dataset} = event.params;
  const versions = await versionsOf(dataset);
  if (!versions) {
    error(404);
  }
  const found = await readJson<Manifest>(dataset, 'manifest.json');
  served(event, found?.release);
  const manifest = found?.data;
  return {
    dataset,
    versions: versions.map(each => ({
      version: each.version,
      channel: each.channel,
      created: new Date(each.created),
      bytes: each.bytes,
      withdrawn: each.withdrawn ? new Date(each.withdrawn) : undefined,
      reason: each.reason,
      successor: each.successor,
    })),
    served: manifest && {
      version: manifest.version,
      licence: manifest.license,
      sources: (manifest.attributions ?? []).map(sourceOf),
      descriptors: [
        'manifest.json',
        ...descriptors.flatMap(name => manifest[name] ?? []),
      ],
    },
    ...(manifest && (await describedBy(manifest))),
  };
}
