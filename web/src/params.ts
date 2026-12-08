import {defineParams} from '@sveltejs/kit/params';
import {isGame, isUnitGame} from '#lib/games.ts';

/** The words an address may hold where a route names a matcher. */
export const params = defineParams({
  game: (param: string) => (isGame(param) ? param : undefined),
  units: (param: string) => (isUnitGame(param) ? param : undefined),
});
