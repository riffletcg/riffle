import {byNumber, named, readGrouped} from '#lib/server/pages.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  const {game, set} = event.params;
  const {data, release, row} = await readGrouped(
    event,
    'catalog',
    `sets/${encodeURIComponent(set)}.json`,
    game,
    'sets',
  );
  const products = new Map((data.products ?? []).map(p => [p.product_id, p]));
  return {
    release: named(release),
    code: String(row.code),
    name: String(row.name),
    type: row.set_type ? String(row.set_type) : undefined,
    released: row.released_at ? String(row.released_at) : undefined,
    printings: (data.printings ?? [])
      .map(printing => ({
        product_id: String(printing.product_id),
        item_id: String(printing.item_id),
        name: String(
          products.get(printing.product_id)?.name ?? printing.item_id,
        ),
        number: String(printing.collector_number),
        rarity: printing.rarity,
      }))
      .sort((a, b) => byNumber(a.number, b.number)),
  };
}
