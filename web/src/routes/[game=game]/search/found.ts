import type {Row} from 'riffle-core';
import {hits, type Hit, type SearchData} from '#lib/catalog.ts';

/** A card a search found, with what the printings it matched say of it when the device answered. */
export interface Found extends Hit {
  cost?: string;
  type?: string;
  /** The codes of the sets the matched printings are in. */
  sets?: string[];
  /** The lowest price, in US dollars, of the matched printings that have one. */
  usd?: number;
}

const fieldsOf = new WeakMap<SearchData, Map<string, Row['fields']>>();

/** Each printing's fields, by its id, worked out once for each dataset. */
function printings(data: SearchData) {
  if (!fieldsOf.has(data)) {
    fieldsOf.set(data, new Map(data.rows.map(row => [row.id, row.fields])));
  }
  return fieldsOf.get(data)!;
}

/** Turns the printings a search matched into the cards they are printings of, each with its details. */
export function found(ids: readonly string[], data: SearchData): Found[] {
  const fields = printings(data);
  const matched = new Map<string, Row['fields'][]>();
  for (const id of ids) {
    const item = data.itemOf.get(id) ?? id;
    const own = fields.get(id);
    if (own) {
      matched.set(item, [...(matched.get(item) ?? []), own]);
    }
  }
  return hits(ids, data).map(hit => {
    const all = matched.get(hit.item_id) ?? [];
    const [first] = all;
    const prices = all
      .map(each => Number((each.prices as Record<string, string>)?.usd))
      .filter(price => price > 0);
    return {
      ...hit,
      cost: typeof first?.mana_cost === 'string' ? first.mana_cost : undefined,
      type: typeof first?.type === 'string' ? first.type : undefined,
      sets: [
        ...new Set(
          all.flatMap(each =>
            typeof each.set === 'string' ? [each.set.toUpperCase()] : [],
          ),
        ),
      ],
      usd: prices.length ? Math.min(...prices) : undefined,
    };
  });
}
