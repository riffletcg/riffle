import {
  byType,
  mainSection as main,
  measures,
  otherType,
  summarize,
  typeOf,
} from '#lib/components/lists/deck.ts';
import {games} from '#lib/games.ts';
import {
  formatNamer,
  named,
  readGrouped,
  type Grouped,
} from '#lib/server/pages.ts';
import {readJson, readTable, type Release} from '#lib/server/release.ts';
import type {PageServerLoadEvent} from './$types';

/** What the catalog says of one card that a deck's page shows. */
interface Card {
  type: string;
  cost?: string;
  value?: number;
}

export async function load(event: PageServerLoadEvent) {
  const {game, list} = event.params;
  const [{data, release, row}, events, formatName] = await Promise.all([
    readGrouped(
      event,
      'metagame',
      `lists/${encodeURIComponent(list)}.json`,
      game,
      'lists',
    ),
    readTable('metagame', 'events'),
    formatNamer(game),
  ]);
  const entries = (data.entries ?? []).map(entry => ({
    line: Number(entry.line),
    section: String(entry.section),
    count: Number(entry.qty),
    name: String(entry.name),
    item: entry.item_id ? String(entry.item_id) : undefined,
  }));

  // Each card's type, cost, and value on the curve are the catalog's, read
  // once for each card the list names.
  const items = [
    ...new Set(entries.flatMap(entry => (entry.item ? [entry.item] : []))),
  ];
  const read = await Promise.all(
    items.map(item =>
      readJson<Grouped>('catalog', `items/${encodeURIComponent(item)}.json`),
    ),
  );
  const catalog = read.find(found => found)?.release;
  const {field} = measures[game];
  const cards = new Map<string, Card>(
    items.map((item, at) => {
      const found = read[at]?.data;
      const own = found?.[games[game].cards.table]?.[0];
      const face = found?.faces?.[0];
      const value = own?.[field];
      return [
        item,
        {
          type: typeOf(game, face?.type_line as string | undefined),
          cost: (own?.mana_cost ?? face?.cost ?? undefined) as
            string | undefined,
          value: typeof value === 'number' ? value : undefined,
        },
      ];
    }),
  );
  const lines = entries
    .sort((a, b) => a.line - b.line)
    .map(entry => ({
      ...entry,
      ...((entry.item && cards.get(entry.item)) || {type: otherType}),
    }));

  const sections = [...new Set(lines.map(line => line.section))].map(
    section => {
      const held = lines.filter(line => line.section === section);
      const types =
        section === main
          ? [...new Set(held.map(line => line.type))].sort(byType(game))
          : [undefined];
      return {
        section,
        count: held.reduce((sum, line) => sum + line.count, 0),
        groups: types.map(type => {
          const grouped = held.filter(line => !type || line.type === type);
          return {
            type,
            count: grouped.reduce((sum, line) => sum + line.count, 0),
            lines: grouped,
          };
        }),
      };
    },
  );
  const played = events?.rows.find(each => each.event_id === row.event_id);

  return {
    releases: [release, catalog]
      .filter((each): each is Release => each !== undefined)
      .map(named),
    event: {
      id: String(row.event_id),
      name: played?.name,
      format: played && formatName(played.format),
      date: played?.date,
    },
    rank: row.rank === null ? undefined : Number(row.rank),
    record: {
      wins: Number(row.wins ?? 0),
      losses: Number(row.losses ?? 0),
      draws: Number(row.draws ?? 0),
    },
    archetype: data.archetypes?.[0]?.archetype as string | undefined,
    sections,
    summary: summarize(lines.filter(line => line.section === main)),
    text: sections
      .map(({section, groups}) =>
        [
          `${section}:`,
          ...groups.flatMap(group =>
            group.lines.map(line => `${line.count} ${line.name}`),
          ),
        ].join('\n'),
      )
      .join('\n\n'),
  };
}
