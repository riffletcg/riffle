import {named, served} from '#lib/server/pages.ts';
import {readColumns} from '#lib/server/release.ts';
import {gameOf} from '../read.server.ts';
import type {PageServerLoadEvent} from './$types';

/** Every unit of the game, by faction and then by name. */
export async function load(event: PageServerLoadEvent) {
  const {game} = event.params;
  const shown = await gameOf(game);
  // The units table names no unit; the items table names every item.
  const [units, items] = await Promise.all([
    readColumns('catalog', 'units', ['item_id', 'game_id', 'faction', 'role']),
    readColumns('catalog', 'items', ['item_id', 'game_id', 'name']),
  ]);
  const names = new Map(
    (items?.rows ?? [])
      .filter(row => row.game_id === game)
      .map(row => [String(row.item_id), String(row.name)]),
  );
  served(event, shown.release);
  return {
    game: shown.name,
    notices: shown.notices,
    release: named(shown.release),
    units: (units?.rows ?? [])
      .filter(row => row.game_id === game && names.has(String(row.item_id)))
      .map(row => ({
        item: String(row.item_id),
        name: names.get(String(row.item_id))!,
        faction: String(row.faction),
        rank: row.role ? String(row.role) : undefined,
      }))
      .sort(
        (a, b) =>
          a.faction.localeCompare(b.faction, 'en') ||
          a.name.localeCompare(b.name, 'en'),
      ),
  };
}
