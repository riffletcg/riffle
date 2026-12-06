import {error} from '@sveltejs/kit';
import {named, served} from '#lib/server/pages.ts';
import {readTable} from '#lib/server/release.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const found = await readTable('metagame', 'events');
  if (!found) {
    error(503);
  }
  served(event, found.release);
  return {
    release: named(found.release),
    events: found.rows
      .filter(row => row.game_id === event.params.game)
      .sort((a, b) => b.date.localeCompare(a.date))
      .map(row => ({
        id: row.event_id,
        name: row.name,
        format: row.format,
        date: row.date,
        players: row.players ? Number(row.players) : undefined,
      })),
  };
}
