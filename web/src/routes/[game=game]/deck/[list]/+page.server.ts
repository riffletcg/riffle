import {byType, mainSection as main, summarize, typeOf} from '#lib/deck.ts';
import {
  formatNamer,
  named,
  readGrouped,
  servedToReader,
} from '#lib/server/pages.ts';
import {readTable} from '#lib/server/release.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const {game, list} = event.params;
  const [{data, release, row}, events, formatName] = await Promise.all([
    readGrouped(
      'metagame',
      `lists/${encodeURIComponent(list)}.json`,
      game,
      'lists',
    ),
    readTable('metagame', 'events'),
    formatNamer(game),
  ]);
  servedToReader(event, release);
  // Each line carries what the catalog says of its card: its type, its cost,
  // and its value on the curve.
  const lines = (data.list_cards ?? [])
    .map(line => ({
      line: Number(line.line),
      section: String(line.section),
      count: Number(line.qty),
      name: String(line.name),
      item: line.item_id ? String(line.item_id) : undefined,
      type: typeOf(game, (line.type_line ?? undefined) as string | undefined),
      cost: (line.cost ?? undefined) as string | undefined,
      value: typeof line.cost_value === 'number' ? line.cost_value : undefined,
    }))
    .sort((a, b) => a.line - b.line);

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
    releases: [named(release)],
    event: {
      id: String(row.event_id),
      name: played?.name,
      format: played?.format,
      formatName: played && formatName(played.format),
      date: played?.date,
    },
    player: row.player_id ? String(row.player_id) : undefined,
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
