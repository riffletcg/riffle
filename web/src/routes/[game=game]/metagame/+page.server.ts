import {error} from '@sveltejs/kit';
import {loadCore} from '#lib/server/core.ts';
import {formatNamer, named, served, type Grouped} from '#lib/server/pages.ts';
import {readJson, readTable} from '#lib/server/release.ts';
import {share} from '#lib/statistics.ts';
import type {PageServerLoadEvent} from './$types';

/** The spans of time a reader may choose, in days back from the newest event; 0 is every event. */
const windows = [30, 90, 365, 0];

// Each event's lists are a file of their own, so a page reads at most this
// many of the newest events in the span chosen.
const most = 200;

const day = 86_400_000;

/**
 * The archetypes played in one format over a span of time, with each one's
 * share of the lists and its best finish, and the events they came from.
 */
export async function load(event: PageServerLoadEvent) {
  const [found, formatName] = await Promise.all([
    readTable('metagame', 'events'),
    formatNamer(event.params.game),
  ]);
  if (!found) {
    error(503);
  }
  served(event, found.release);
  const all = found.rows
    .filter(row => row.game_id === event.params.game)
    .sort((a, b) => b.date.localeCompare(a.date));

  // The formats most played come first, and the newest event's is shown
  // unless the reader chose another.
  const played = new Map<string, number>();
  for (const row of all) {
    played.set(row.format, (played.get(row.format) ?? 0) + 1);
  }
  const formats = [...played.keys()].sort(
    (a, b) => played.get(b)! - played.get(a)! || a.localeCompare(b),
  );
  const asked = event.url.searchParams;
  const format = played.has(asked.get('format') ?? '')
    ? asked.get('format')!
    : all[0]?.format;
  const days = windows.includes(Number(asked.get('days') ?? windows[0]))
    ? Number(asked.get('days') ?? windows[0])
    : windows[0];

  const ofFormat = all.filter(row => row.format === format);
  const newest = ofFormat[0]?.date;
  const since =
    newest && days
      ? new Date(Date.parse(newest) - (days - 1) * day)
          .toISOString()
          .slice(0, 10)
      : undefined;
  const inSpan = ofFormat.filter(row => !since || row.date >= since);
  const chosen = inSpan.slice(0, most);

  const files = await Promise.all(
    chosen.map(row =>
      readJson<Grouped>(
        'metagame',
        `events/${encodeURIComponent(row.event_id)}.json`,
      ),
    ),
  );
  const archetypes = new Map<
    string,
    {count: number; best: {list: string; rank?: number; wins: number}}
  >();
  let lists = 0;
  files.forEach(file => {
    const archetypeOf = new Map(
      (file?.data.archetypes ?? []).map(row => [
        row.list_id,
        String(row.archetype),
      ]),
    );
    for (const list of file?.data.lists ?? []) {
      lists += 1;
      const archetype = archetypeOf.get(list.list_id);
      if (archetype) {
        const finish = {
          list: String(list.list_id),
          rank: list.rank === null ? undefined : Number(list.rank),
          wins: Number(list.wins ?? 0),
        };
        const held = archetypes.get(archetype);
        // The best finish is the best place, then the most wins; the
        // events are read newest first, so a tie keeps the newer list.
        const better =
          !held ||
          (finish.rank ?? Infinity) < (held.best.rank ?? Infinity) ||
          (finish.rank === held.best.rank && finish.wins > held.best.wins);
        archetypes.set(archetype, {
          count: (held?.count ?? 0) + 1,
          best: better ? finish : held.best,
        });
      }
    }
  });
  const classified = [...archetypes.values()].reduce(
    (sum, each) => sum + each.count,
    0,
  );
  const core = classified ? await loadCore() : undefined;

  return {
    release: named(found.release),
    formats: formats.map(id => ({id, name: formatName(id)})),
    format,
    windows,
    days,
    // The days of the oldest and the newest event read.
    from: chosen.at(-1)?.date,
    to: newest,
    // How many events the span holds; the newest of them, at most `most`, are
    // read and listed in `events`.
    held: inSpan.length,
    lists,
    archetypes: [...archetypes]
      .sort((a, b) => b[1].count - a[1].count || a[0].localeCompare(b[0]))
      .map(([label, {count, best}]) => ({
        label,
        best,
        estimate: share(core!, count, classified),
      })),
    events: chosen.map((row, at) => ({
      id: row.event_id,
      name: row.name,
      date: row.date,
      players: row.players ? Number(row.players) : undefined,
      lists: files[at]?.data.lists?.length ?? 0,
    })),
  };
}
