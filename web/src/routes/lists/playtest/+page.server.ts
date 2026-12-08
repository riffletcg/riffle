import {pairReleases} from '#lib/playtest/releases.ts';
import {readIndex, release, releaseFile} from '#lib/server/release.ts';

/**
 * The releases a playtest reads: the search tables its lists are matched by,
 * and the catalog release paired with the behaviours release built from it.
 */
export async function load() {
  const [search, pairing] = await Promise.all([
    release('search'),
    pairReleases({
      served: async dataset => (await release(dataset))?.version,
      versions: async dataset =>
        ((await readIndex())?.datasets[dataset] ?? []).map(
          entry => entry.version,
        ),
      manifest: async (dataset, version) => {
        const found = await releaseFile(dataset, version, 'manifest.json');
        return 'object' in found && 'body' in found.object
          ? new Response(found.object.body).arrayBuffer()
          : undefined;
      },
    }),
  ]);
  return {search: search?.version, ...pairing};
}
