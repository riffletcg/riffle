import {error} from '@sveltejs/kit';
import {readTable} from '#lib/server/release.ts';
import {named, served, setsOf} from '#lib/server/pages.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const sets = await setsOf(event.params.game);
  const release = (await readTable('catalog', 'sets'))?.release;
  if (!release) {
    error(503);
  }
  served(event, release);
  return {
    release: named(release),
    sets: [...sets.values()].map(set => ({
      id: set.set_id,
      code: set.code,
      name: set.name,
      released: set.released_at,
    })),
  };
}
