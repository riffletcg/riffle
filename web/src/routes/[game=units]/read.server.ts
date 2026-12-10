/**
 * What the pages of a game built from units read from the catalog release
 * beyond a unit's own file: the game's name and its publisher's notices,
 * which the release carries, so the site holds no words of its own about
 * such a game.
 */
import {error} from '@sveltejs/kit';
import {unitGames, type UnitGame} from '#lib/games.ts';
import type {Attribution} from '#lib/server/datasets.ts';
import {readColumns, readJson} from '#lib/server/release.ts';

/** The game's name, as the release's `games` table gives it. */
async function nameOf(game: UnitGame) {
  const found = await readColumns('catalog', 'games', ['game_id', 'name']);
  const row = found?.rows.find(each => each.game_id === game);
  return row ? String(row.name) : undefined;
}

/**
 * The notices the release's sources ask for with the game's data: those of
 * every source its own unit columns come from.
 */
function noticesOf(attributions: Attribution[], game: UnitGame) {
  const own = `${unitGames[game].units.table}.`;
  return attributions
    .filter(each => each.columns.some(column => column.startsWith(own)))
    .flatMap(each => [each.text, ...(each.notices ?? [])]);
}

/**
 * Reads the game's name and notices from the served catalog release, or
 * answers 503 when the release cannot be read or does not name the game.
 */
export async function gameOf(game: UnitGame) {
  const manifest = await readJson<{attributions?: Attribution[]}>(
    'catalog',
    'manifest.json',
  );
  const name = manifest && (await nameOf(game));
  if (!manifest || !name) {
    error(503);
  }
  return {
    name,
    notices: noticesOf(manifest.data.attributions ?? [], game),
    release: manifest.release,
  };
}
