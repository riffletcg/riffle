import {error} from '@sveltejs/kit';
import {mainSection, sideboardSection} from '#lib/deck.ts';
import {loadCore} from '#lib/server/core.ts';
import type {Grouped} from '#lib/server/pages.ts';
import {readColumns, readJson} from '#lib/server/release.ts';
import {againstOthers, share, winRate} from '#lib/statistics.ts';
import {readField, spanOf} from '../../../metagame/field.server.ts';
import type {PageServerLoadEvent} from './$types';

/** A card the archetype's lists play in one section, and how many copies each plays. */
interface Played {
  name: string;
  item?: string;
  lists: number;
  copies: number;
  /** How many lists play each number of copies. */
  counts: Map<number, number>;
}

/**
 * One archetype of a format over a span of time: its share of the lists, its
 * match win rate without mirrors and against each archetype it met, the cards
 * its lists play, and its lists in the span's newest events.
 */
export async function load(event: PageServerLoadEvent) {
  const {game, format, archetype} = event.params;
  const days = spanOf(event.url.searchParams);
  // The card tables are large, so only this archetype's rows of them are read.
  const keys = ['game_id', 'format', 'days', 'archetype'];
  const ofArchetype = {
    game_id: {$eq: game},
    format: {$eq: format},
    days: {$eq: days},
    archetype: {$eq: archetype},
  };
  const card = ['section', 'name', 'item_id', 'lists', 'copies'];
  const [field, cardRows, copyRows] = await Promise.all([
    readField(event, game, format, days),
    readColumns('metagame', 'archetype_cards', [...keys, ...card], ofArchetype),
    readColumns(
      'metagame',
      'archetype_card_copies',
      [...keys, ...card],
      ofArchetype,
    ),
  ]);
  const own = field.archetypes.get(archetype);
  // A shorter span may hold none of an archetype's lists; every event holding
  // none means there is no such archetype.
  if (!own && !days) {
    error(404);
  }
  const classified = [...field.archetypes.values()].reduce(
    (sum, each) => sum + each.lists,
    0,
  );
  const core = await loadCore();

  const against = field.matchups[archetype] ?? {};
  const overall = againstOthers(archetype, against);
  const mirror = against[archetype];
  // The hardest matchups first: those whose interval reaches least high.
  const opponents = Object.entries(against)
    .filter(([label]) => label !== archetype)
    .map(([label, tally]) => ({
      label,
      ...tally,
      estimate: winRate(core, tally),
    }))
    .sort(
      (a, b) =>
        (Number.isNaN(a.estimate.high) ? 2 : a.estimate.high) -
          (Number.isNaN(b.estimate.high) ? 2 : b.estimate.high) ||
        a.estimate.value - b.estimate.value ||
        a.label.localeCompare(b.label),
    );

  // Each source's rows are its own, so a card's lists and copies are added up
  // over the sources.
  const sections = new Map<string, Map<string, Played>>();
  const cardOf = (row: Record<string, unknown>) => {
    const section = String(row.section);
    const item = row.item_id ? String(row.item_id) : undefined;
    const key = item ?? String(row.name);
    if (!sections.has(section)) {
      sections.set(section, new Map());
    }
    const cards = sections.get(section)!;
    if (!cards.has(key)) {
      cards.set(key, {
        name: String(row.name),
        item,
        lists: 0,
        copies: 0,
        counts: new Map(),
      });
    }
    return cards.get(key)!;
  };
  for (const row of cardRows?.rows ?? []) {
    const card = cardOf(row);
    card.lists += Number(row.lists);
    card.copies += Number(row.copies);
  }
  for (const row of copyRows?.rows ?? []) {
    const {counts} = cardOf(row);
    const copies = Number(row.copies);
    counts.set(copies, (counts.get(copies) ?? 0) + Number(row.lists));
  }
  const order = (section: string) =>
    section === mainSection ? 0 : section === sideboardSection ? 2 : 1;

  // The archetype's lists, from the events the metagame page lists.
  const files = await Promise.all(
    field.events.map(each =>
      readJson<Grouped>(
        'metagame',
        `events/${encodeURIComponent(each.id)}.json`,
      ),
    ),
  );
  const lists = files.flatMap((file, at) => {
    const ofOwn = new Set(
      (file?.data.archetypes ?? [])
        .filter(row => row.archetype === archetype)
        .map(row => row.list_id),
    );
    const held = field.events[at];
    return (file?.data.lists ?? [])
      .filter(list => ofOwn.has(list.list_id))
      .map(list => ({
        id: String(list.list_id),
        event: held.id,
        eventName: held.name,
        date: held.date,
        rank: list.rank === null ? undefined : Number(list.rank),
        wins: Number(list.wins ?? 0),
        losses: Number(list.losses ?? 0),
        draws: Number(list.draws ?? 0),
        player: list.player_id ? String(list.player_id) : undefined,
      }));
  });

  const count = own?.lists ?? 0;
  return {
    release: field.release,
    format,
    formatName: field.formatName,
    days: field.days,
    windows: field.windows,
    from: field.from,
    to: field.to,
    held: field.held,
    events: field.events.length,
    archetype,
    classified,
    share: share(core, count, classified),
    overall: {...overall, estimate: winRate(core, overall)},
    mirrors: mirror ? mirror.wins + mirror.losses + mirror.draws : 0,
    opponents,
    best: own?.best,
    sections: [...sections]
      .sort(([a], [b]) => order(a) - order(b) || a.localeCompare(b))
      .map(([section, cards]) => ({
        section,
        cards: [...cards.values()]
          .sort((a, b) => b.lists - a.lists || a.name.localeCompare(b.name))
          .map(({counts, ...card}) => ({
            ...card,
            estimate: share(core, card.lists, count),
            mean: card.copies / card.lists,
            // The numbers of copies played, the most lists first.
            counts: [...counts]
              .sort((a, b) => b[1] - a[1] || b[0] - a[0])
              .map(([copies, lists]) => ({copies, lists})),
          })),
      })),
    lists,
  };
}
