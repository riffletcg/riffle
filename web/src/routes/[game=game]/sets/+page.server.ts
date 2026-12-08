import {error} from '@sveltejs/kit';
import {readTable} from '#lib/server/release.ts';
import {named, served, setsOf} from '#lib/server/pages.ts';
import {count} from './count.ts';
import type {PageServerLoadEvent} from './$types';

/** The orders the index can be read in; the first is the one it opens in. */
const sorts = ['released', 'name', 'code'] as const;

export async function load(event: PageServerLoadEvent) {
  const sets = await setsOf(event.params.game);
  const release = (await readTable('catalog', 'sets'))?.release;
  if (!release) {
    error(503);
  }
  served(event, release);
  const asked = event.url.searchParams.get('sort');
  const sort = sorts.find(each => each === asked) ?? sorts[0];
  const q = event.url.searchParams.get('q')?.trim() ?? '';
  const folded = q.toLocaleLowerCase('en');
  const all = [...sets.values()].map(set => ({
    id: set.set_id,
    code: set.code,
    name: set.name,
    type: set.set_type,
    released: set.released_at,
    cards: count(set.card_count),
  }));
  // The sets come newest first; a reader may ask for them by name or code instead.
  const shown = all.filter(
    set =>
      !folded ||
      set.name.toLocaleLowerCase('en').includes(folded) ||
      set.code.toLocaleLowerCase('en').includes(folded),
  );
  if (sort !== 'released') {
    shown.sort((a, b) => a[sort].localeCompare(b[sort], 'en'));
  }
  return {release: named(release), total: all.length, sets: shown, sort, q};
}
