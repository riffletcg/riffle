/**
 * The field of one format over a span of time, as the metagame release counts
 * it: each archetype's lists and best finish, and its matches against each
 * archetype. The build counts them over spans of days back from each source's
 * newest event, so each row names its span's first and last day, and the
 * field adds up the sources' rows. The metagame and archetype pages are built
 * from it, with the events the span holds.
 */
import {error, type RequestEvent} from '@sveltejs/kit';
import {formatNamer, named, served} from '#lib/server/pages.ts';
import {readTable} from '#lib/server/release.ts';
import {countedShare, type Matchups} from '#lib/statistics.ts';

/** The spans of time a reader may choose, in days back from the newest event; 0 is every event. */
export const windows = [30, 90, 365, 0];

/** The most of the span's events a page lists, newest first. */
export const listedEvents = 50;

/** A list's finish: the list, its place, and its match wins. */
export interface Finish {
  list: string;
  rank?: number;
  wins: number;
}

/** Says whether a list finished above another: a better place, then more wins. */
export const finishedAbove = (
  list: Pick<Finish, 'rank' | 'wins'>,
  other: Pick<Finish, 'rank' | 'wins'>,
) =>
  (list.rank ?? Infinity) < (other.rank ?? Infinity) ||
  (list.rank === other.rank && list.wins > other.wins);

/** Returns the span a reader asked for, or the first one. */
export function spanOf(asked: URLSearchParams): number {
  const days = Number(asked.get('days') ?? windows[0]);
  return windows.includes(days) ? days : windows[0];
}

/** Reads a count the release may leave empty, such as a place no event gave. */
const counted = (value: string) => (value === '' ? undefined : Number(value));

/**
 * Reads the field of a game's format over the span of days back from its
 * newest event. With no format named, the format of the game's newest event
 * is read; a format the game has no event of is not found.
 */
export async function readField(
  event: Pick<RequestEvent, 'setHeaders'>,
  game: string,
  asked: string | undefined,
  days: number,
) {
  const [found, counts, matchups, formatName] = await Promise.all([
    readTable('metagame', 'events'),
    readTable('metagame', 'archetype_counts'),
    readTable('metagame', 'archetype_matchups'),
    formatNamer(game),
  ]);
  if (!found) {
    error(503);
  }
  served(event, found.release);
  const all = found.rows
    .filter(row => row.game_id === game)
    .sort((a, b) => b.date.localeCompare(a.date));

  // The formats most played come first.
  const played = new Map<string, number>();
  for (const row of all) {
    played.set(row.format, (played.get(row.format) ?? 0) + 1);
  }
  const formats = [...played.keys()].sort(
    (a, b) => played.get(b)! - played.get(a)! || a.localeCompare(b),
  );
  const format = asked ?? all[0]?.format;
  if (asked !== undefined && !played.has(asked)) {
    error(404);
  }

  const ofSpan = (row: Record<string, string>) =>
    row.game_id === game && row.format === format && Number(row.days) === days;
  const countRows = (counts?.rows ?? []).filter(ofSpan);
  const matchupRows = (matchups?.rows ?? []).filter(ofSpan);

  // Each source's span ends at its own newest event.
  const spans = new Map(countRows.map(row => [row.source, row]));
  const held = all.filter(row => {
    const span = spans.get(row.source);
    return (
      row.format === format &&
      span !== undefined &&
      row.date >= span.since &&
      row.date <= span.until
    );
  });

  const archetypes = new Map<string, {lists: number; best: Finish}>();
  for (const row of countRows) {
    const best = {
      list: row.best_list_id,
      rank: counted(row.best_rank),
      wins: counted(row.best_wins) ?? 0,
    };
    const kept = archetypes.get(row.archetype);
    archetypes.set(row.archetype, {
      lists: (kept?.lists ?? 0) + Number(row.lists),
      best: !kept || finishedAbove(best, kept.best) ? best : kept.best,
    });
  }

  const against: Matchups = {};
  let matches = 0;
  for (const row of matchupRows) {
    const tally = ((against[row.archetype] ??= {})[row.opponent] ??= {
      wins: 0,
      losses: 0,
      draws: 0,
    });
    const [wins, losses, draws] = [row.wins, row.losses, row.draws].map(Number);
    tally.wins += wins;
    tally.losses += losses;
    tally.draws += draws;
    matches +=
      (wins + losses + draws) * countedShare(row.archetype, row.opponent);
  }

  const firsts = countRows.map(row => row.since).sort();
  const lasts = countRows.map(row => row.until).sort();
  return {
    release: named(found.release),
    formats: formats.map(id => ({id, name: formatName(id)})),
    format,
    formatName: format && formatName(format),
    windows,
    days,
    // The first and the last day of the span, over every source.
    from: firsts[0],
    to: lasts.at(-1),
    // How many events the span holds; the newest of them, at most
    // `listedEvents`, are listed in `events`.
    held: held.length,
    events: held.slice(0, listedEvents).map(row => ({
      id: row.event_id,
      name: row.name,
      date: row.date,
      players: counted(row.players),
    })),
    archetypes,
    matchups: against,
    matches,
  };
}
