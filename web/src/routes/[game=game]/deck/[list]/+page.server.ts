import {named, readGrouped} from '#lib/server/pages.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const {game, list} = event.params;
  const {data, release, row} = await readGrouped(
    event,
    'metagame',
    `lists/${encodeURIComponent(list)}.json`,
    game,
    'lists',
  );
  const entries = (data.entries ?? []).map(entry => ({
    line: Number(entry.line),
    section: String(entry.section),
    count: Number(entry.qty),
    name: String(entry.name),
    item: entry.item_id ? String(entry.item_id) : undefined,
  }));
  const sections = [...new Set(entries.map(entry => entry.section))].map(
    section => {
      const lines = entries
        .filter(entry => entry.section === section)
        .sort((a, b) => a.line - b.line);
      return {
        section,
        lines,
        count: lines.reduce((sum, line) => sum + line.count, 0),
      };
    },
  );
  return {
    release: named(release),
    event: String(row.event_id),
    rank: row.rank === null ? undefined : Number(row.rank),
    record: {
      wins: Number(row.wins ?? 0),
      losses: Number(row.losses ?? 0),
      draws: Number(row.draws ?? 0),
    },
    archetype: data.archetypes?.[0]?.archetype as string | undefined,
    sections,
    text: sections
      .map(({section, lines}) =>
        [
          `${section}:`,
          ...lines.map(line => `${line.count} ${line.name}`),
        ].join('\n'),
      )
      .join('\n\n'),
  };
}
