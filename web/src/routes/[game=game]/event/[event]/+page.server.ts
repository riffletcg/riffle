import {loadCore} from '#lib/server/core.ts';
import {handlesOf} from '#lib/server/metagame.ts';
import {
  formatNamer,
  named,
  readGrouped,
  servedToReader,
} from '#lib/server/pages.ts';
import {share} from '#lib/statistics.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const {game} = event.params;
  const [core, formatName, handles, {data, release, row}] = await Promise.all([
    loadCore(),
    formatNamer(game),
    handlesOf(event, game, event.params.event),
    readGrouped(
      'metagame',
      `events/${encodeURIComponent(event.params.event)}.json`,
      game,
      'events',
    ),
  ]);
  servedToReader(event, release);
  const archetypeOf = new Map(
    (data.archetypes ?? []).map(found => [
      found.list_id,
      String(found.archetype),
    ]),
  );
  const lists = (data.lists ?? [])
    .map(list => ({
      id: String(list.list_id),
      rank: list.rank === null ? undefined : Number(list.rank),
      wins: Number(list.wins ?? 0),
      losses: Number(list.losses ?? 0),
      draws: Number(list.draws ?? 0),
      archetype: archetypeOf.get(list.list_id),
      ...handles.get(String(list.list_id)),
    }))
    .sort((a, b) => (a.rank ?? Infinity) - (b.rank ?? Infinity));
  const counts = new Map<string, number>();
  for (const list of lists) {
    if (list.archetype) {
      counts.set(list.archetype, (counts.get(list.archetype) ?? 0) + 1);
    }
  }
  const classified = [...counts.values()].reduce(
    (sum, count) => sum + count,
    0,
  );
  return {
    release: named(release),
    name: String(row.name),
    format: String(row.format),
    formatName: formatName(String(row.format)),
    date: String(row.date),
    players: row.players === null ? undefined : Number(row.players),
    lists,
    archetypes: [...counts]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .map(([label, count]) => ({
        label,
        estimate: share(core, count, classified),
      })),
  };
}
