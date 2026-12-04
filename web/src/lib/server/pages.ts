/**
 * What the pages built from releases share: how an answer is cached, and the
 * sets a game's printings are named by.
 */
import {error, type RequestEvent} from '@sveltejs/kit';
import {readJson, readTable, releaseHeader, type Release} from './release.ts';

/** Rows of one table, as a release's JSON file for an item, a set, an event, or a list holds them. */
export type Grouped = Record<
  string,
  Array<Record<string, unknown>> | undefined
>;

/**
 * Reads the JSON file of one thing in a dataset's served release, or answers
 * 404 when the release has none for that game.
 */
export async function readGrouped(
  event: Pick<RequestEvent, 'setHeaders'>,
  dataset: string,
  path: string,
  game: string,
  table: string,
): Promise<{data: Grouped; release: Release; row: Record<string, unknown>}> {
  const found = await readJson<Grouped>(dataset, path);
  const row = found?.data[table]?.[0];
  if (!found || !row || row.game_id !== game) {
    error(404);
  }
  served(event, found.release);
  return {data: found.data, release: found.release, row};
}

/**
 * Marks an answer with the releases it was built from, and lets a cache keep
 * it for a short while: a new release reaches readers within minutes.
 */
export function served(
  {setHeaders}: Pick<RequestEvent, 'setHeaders'>,
  ...releases: Release[]
) {
  setHeaders({
    ...releaseHeader(...releases),
    'Cache-Control': 'public, max-age=300',
  });
}

/** Names a release as `dataset/version`. */
export const named = (release: Release) =>
  `${release.dataset}/${release.version}`;

/** A game's sets, by their ids, newest first. */
export async function setsOf(game: string) {
  const found = await readTable('catalog', 'sets');
  const sets = (found?.rows ?? [])
    .filter(set => set.game_id === game)
    .sort((a, b) => b.released_at.localeCompare(a.released_at));
  return new Map(sets.map(set => [set.set_id, set]));
}

/** Orders collector numbers as people read them: 2 before 10. */
export const byNumber = (a: string, b: string) =>
  a.localeCompare(b, 'en', {numeric: true});
