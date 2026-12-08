/**
 * What the pages built from releases share: how an answer is cached, the sets
 * a game's printings are named by, and the names of its formats.
 */
import {error, type RequestEvent} from '@sveltejs/kit';
import {
  listFiles,
  readJson,
  readTable,
  release,
  releaseHeader,
  type Release,
} from './release.ts';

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

async function readFormatNames(game: string) {
  const {files} = await listFiles('catalog', `formats/${game}/`);
  const read = await Promise.all(
    files.map(file =>
      readJson<{format: string; name: string}>('catalog', file),
    ),
  );
  return new Map(
    read.flatMap(each => (each ? [[each.data.format, each.data.name]] : [])),
  );
}

const formatNames = new Map<string, Promise<Map<string, string>>>();

/**
 * The formats the catalog release defines for a game, each id with its name,
 * such as "Pauper Commander" for `paupercommander`, read once for each release.
 */
export async function formatsOf(game: string) {
  const key = `${(await release('catalog'))?.folder}${game}`;
  if (!formatNames.has(key)) {
    formatNames.set(key, readFormatNames(game));
  }
  return formatNames.get(key)!;
}

/** Names a game's formats; a format the release does not define is called by its id. */
export async function formatNamer(game: string) {
  const names = await formatsOf(game);
  return (format: string) => names.get(format) ?? format;
}

/** Orders collector numbers as people read them: 2 before 10. */
export const byNumber = (a: string, b: string) =>
  a.localeCompare(b, 'en', {numeric: true});
