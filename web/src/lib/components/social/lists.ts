/**
 * Lists people share with each other, as the social pages show them: a
 * version's lines by section, and what of it the reader's collection holds,
 * worked out on the reader's device by the core's worker.
 */
import type {ResolvedEntry} from 'riffle-core';
import type {LotRecord} from '#lib/collection.ts';
import {askWorker} from '#lib/core.ts';
import {games, isGame} from '#lib/games.ts';
import {finish, ownedCounts} from '#lib/lists.ts';
import {rows, sync} from '#lib/saved.ts';
import {t} from '#lib/words.ts';
import type {SharedEntry, SharedList} from '#lib/server/service.ts';

/** A list as others see it, with what the service says of it beyond its lines. */
export interface Shared extends SharedList {
  /** The format it is built for, as the core names formats. */
  format?: string | null;
  /** `deck`, `army`, or `cube`. */
  kind?: string | null;
  /** The id moderation knows what it shows by, which a report names. */
  shown_id?: string | null;
  /** Whether search engines may index its page: it is public, and its owner did not ask them not to. */
  search_indexing: boolean;
}

/** A version of a shared list, when it has one the service can read. */
export type SharedVersion = NonNullable<SharedList['version']>;

/** Says what a list is for and when it last changed. */
export function about(list: Shared): string {
  const game = isGame(list.game) ? t(games[list.game].name) : list.game;
  const updated = new Date(list.updated_at);
  return list.format
    ? t('social.list.aboutFormat', {game, format: list.format, updated})
    : t('social.list.about', {game, updated});
}

/** A version's lines by section, in the order the list gives them. */
export function sectionsOf(
  version: SharedVersion | null | undefined,
): Array<{section: string; entries: SharedEntry[]}> {
  const sections = new Map<string, SharedEntry[]>();
  for (const entry of version?.entries ?? []) {
    const section = sections.get(entry.section) ?? [];
    sections.set(entry.section, [...section, entry]);
  }
  return [...sections].map(([section, entries]) => ({section, entries}));
}

/**
 * A version's lines as the core's resolved entries, each with the line of
 * text it was read from, so the list editor's own reckoning of what a list
 * lacks and costs reads them as it reads its own.
 */
export function resolvedOf(version: SharedVersion): ResolvedEntry[] {
  const lines = version.text.split('\n');
  return version.entries.map(({line, count, name, section, item_id}) => ({
    entry: {line, count, name, section, input: lines[line - 1] ?? name},
    item_id: item_id ?? undefined,
  }));
}

/** How many of a version's played copies a collection holds, and of how many. */
export function ownedOf(
  version: SharedVersion,
  owned: Map<string, number>,
): {owned: number; total: number} {
  const {lines} = finish(resolvedOf(version), owned, new Map(), '');
  return {
    owned: lines.reduce((sum, line) => sum + line.owned, 0),
    total: lines.reduce((sum, line) => sum + line.count, 0),
  };
}

/**
 * The market whose copies a shared list is compared with. A shared list is
 * compared with paper copies, as the list editor compares a list whose format
 * names no market.
 */
export const comparedMarket = 'paper';

/**
 * The copies of each item the reader's collection holds, for each game, read
 * from this device's copy of their saved data once it is unlocked.
 */
export async function ownedByGame(
  games: string[],
  search: string,
): Promise<Map<string, Map<string, number>>> {
  await sync();
  const lots = await rows<LotRecord>('holdings');
  const items = await Promise.all(
    games.map(game => askWorker('itemsOf', game, search, lots)),
  );
  return new Map(
    games.map((game, at) => [
      game,
      ownedCounts(lots, items[at], comparedMarket),
    ]),
  );
}
