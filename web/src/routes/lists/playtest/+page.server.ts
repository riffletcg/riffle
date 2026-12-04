import {release} from '#lib/server/release.ts';

/** The releases a playtest reads: the catalog, its search tables, and the engine's behaviours. */
export async function load() {
  const [catalog, search, behaviours] = await Promise.all(
    ['catalog', 'search', 'behaviours'].map(dataset => release(dataset)),
  );
  return {
    catalog: catalog?.version,
    search: search?.version,
    behaviours: behaviours?.version,
  };
}
