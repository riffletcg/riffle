/**
 * A search's answer as the service gives it: what each item found says of
 * the printings it matched. The device answers with these, and so does the
 * browser tests' stand-in for the service, so both answer as the service
 * does. The items' order is the core's (`order_items`).
 */
import type {Row, Value} from 'riffle-core';

/** One item a search matched. */
export interface Hit {
  item_id: string;
  name: string;
}

/** A card a search found, with what the printings it matched say of it. */
export interface Found extends Hit {
  mana_cost?: string;
  type?: string;
  /** The codes of the sets the matched printings are in, in capitals, each once. */
  sets?: string[];
  /** The lowest price of the matched printings, by currency such as `usd`, as a decimal string as the release gives it. */
  prices?: Record<string, string>;
}

/**
 * Says what the printings of an item a search matched say of it: its cost
 * and type as the first gives them, their sets, and their lowest prices.
 */
export function found(
  item_id: string,
  name: string,
  printings: readonly Row['fields'][],
): Found {
  const text = (value: Value | undefined) =>
    typeof value === 'string' ? value : undefined;
  const sets = new Set<string>();
  const prices: Record<string, string> = {};
  for (const each of printings) {
    if (typeof each.set === 'string') {
      sets.add(each.set.toUpperCase());
    }
    // A price keyed by its currency alone is for the printing without a finish; others are keyed as `usd_foil`.
    const priced = Object.entries(
      (each.prices ?? {}) as Record<string, string>,
    );
    for (const [currency, price] of priced) {
      const held = prices[currency];
      if (
        !currency.includes('_') &&
        Number(price) > 0 &&
        (held === undefined || Number(price) < Number(held))
      ) {
        prices[currency] = price;
      }
    }
  }
  const [first] = printings;
  return {
    item_id,
    name,
    mana_cost: text(first?.mana_cost),
    type: text(first?.type),
    sets: [...sets],
    prices,
  };
}
