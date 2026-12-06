import {games} from '#lib/games.ts';
import {byNumber, named, readGrouped, setsOf} from '#lib/server/pages.ts';
import type {PageServerLoadEvent} from './$types';

type Row = Record<string, unknown>;

export async function load(event: PageServerLoadEvent) {
  const {game, item} = event.params;
  const shown = games[game];
  const {data, release, row} = await readGrouped(
    event,
    'catalog',
    `items/${encodeURIComponent(item)}.json`,
    game,
    'items',
  );
  const sets = await setsOf(game);
  const own = new Map(
    (data[shown.printings.table] ?? []).map(extra => [extra.product_id, extra]),
  );
  const cardColumns = data[shown.cards.table]?.[0] ?? {};
  const printings = (data.printings ?? [])
    .map(printing => {
      const set = sets.get(String(printing.set_id));
      return {
        product_id: String(printing.product_id),
        set_id: set ? String(printing.set_id) : undefined,
        set: set?.code,
        set_name: set?.name,
        number: String(printing.collector_number),
        lang: printing.lang,
        rarity: printing.rarity,
        finishes: printing.finishes,
        own: Object.keys(shown.printings.columns).map(
          column => own.get(printing.product_id)?.[column],
        ),
      };
    })
    .sort(
      (a, b) =>
        String(a.set).localeCompare(String(b.set)) ||
        byNumber(a.number, b.number),
    );
  return {
    release: named(release),
    name: String(row.name),
    item: String(row.item_id),
    faces: (data.faces ?? []).map((face: Row) => ({
      name: String(face.name),
      type: face.type_line,
      text: face.rules_text,
      cost: face.cost,
    })),
    columns: Object.entries(shown.cards.columns).map(([column, label]) => ({
      label,
      value: cardColumns[column],
    })),
    legalities: (data.legalities ?? [])
      .map(legality => ({
        format: String(legality.format),
        market: String(legality.market),
        status: String(legality.status),
      }))
      .sort(
        (a, b) =>
          a.format.localeCompare(b.format) || a.market.localeCompare(b.market),
      ),
    printings,
    rulings: (data.rulings ?? []).map(ruling => ({
      date: String(ruling.published_at),
      text: String(ruling.text),
    })),
  };
}
