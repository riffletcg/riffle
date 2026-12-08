import {unitGames, type UnitGame} from '#lib/games.ts';
import {gameOf} from '../[game=units]/read.server.ts';

/**
 * The names of the games built from units, which the catalog release carries.
 * A build that shows none reads nothing.
 */
export async function load() {
  const shown = Object.keys(unitGames) as UnitGame[];
  return {
    unitGames: await Promise.all(
      shown.map(async game => ({game, name: (await gameOf(game)).name})),
    ),
  };
}
