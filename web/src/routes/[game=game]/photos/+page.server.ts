import {release} from '#lib/server/release.ts';

/** The search release cards are named from, and the release that holds each game's recognition index. */
export async function load() {
  const [search, recognition] = await Promise.all([
    release('search'),
    release('recognition'),
  ]);
  return {search: search?.version, recognition: recognition?.version};
}
