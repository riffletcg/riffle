/**
 * Prices as the market release gives them, and the rules every page reads
 * them by: where an item's prices are read from, which price a copy is worth,
 * how an amount is shown in another currency, and how a product's prices make
 * a history.
 *
 * A price is a decimal written as text, as the release writes it, and is read
 * as a number only to compare or show it. A price the release does not hold
 * is unknown, never zero.
 */
import {SvelteMap, SvelteSet} from 'svelte/reactivity';

/** One vendor's price for one product on one day, as the market release's `prices` table holds it. */
export interface Price {
  date: string;
  vendor: string;
  source: string;
  product_id: string;
  finish: string;
  lang: string;
  condition_scale: string;
  condition: string;
  currency: string;
  /** `sell` for what the vendor sells at, `buy` for what it pays. */
  kind: string;
  price: string;
  qty?: number | null;
}

/** One currency in another on a day, as the market release's `rates` table holds it. */
export interface Rate {
  date: string;
  from_currency: string;
  to_currency: string;
  rate: string;
  source: string;
}

/** One day's price of a product at one vendor, as the service's history gives it. */
export interface Point {
  date: string;
  vendor: string;
  finish: string;
  currency: string;
  price: string;
}

/**
 * The condition a copy is valued in: undefined for the lowest sell price in
 * any condition. Valuing a copy by its own condition is the owner's question
 * (collection value by condition); this is the one place it changes.
 */
export const valuedCondition: string | undefined = undefined;

/** What a price is to be: any of these columns the caller names must match. */
export type Wanted = Partial<
  Pick<Price, 'product_id' | 'finish' | 'currency' | 'vendor' | 'condition'>
>;

/**
 * Returns the lowest price a product sells for among the prices that match,
 * or undefined when none does. Unless a condition is named, it is the one
 * copies are valued in.
 */
export function lowestSell(
  prices: readonly Price[],
  {condition = valuedCondition, ...wanted}: Wanted = {},
): number | undefined {
  const matching = prices.filter(
    price =>
      price.kind === 'sell' &&
      (condition === undefined || price.condition === condition) &&
      Object.entries(wanted).every(
        ([column, value]) => price[column as keyof Wanted] === value,
      ),
  );
  return matching.length
    ? Math.min(...matching.map(price => Number(price.price)))
    : undefined;
}

/**
 * Keeps the prices of vendors in one market, so a copy is never priced in
 * another market's currency. A vendor the release does not list is taken to
 * be in the market.
 */
export function inMarket(
  prices: readonly Price[],
  vendors: Record<string, {market: string}>,
  market: string,
): Price[] {
  return prices.filter(
    price => (vendors[price.vendor]?.market ?? market) === market,
  );
}

/** The currencies copies are sold in, the most common first. */
export function currenciesOf(prices: Iterable<Price[]>): string[] {
  const counts = new Map<string, number>();
  for (const each of prices) {
    for (const {currency, kind} of each) {
      if (kind === 'sell') {
        counts.set(currency, (counts.get(currency) ?? 0) + 1);
      }
    }
  }
  return [...counts.keys()].sort(
    (a, b) => counts.get(b)! - counts.get(a)! || a.localeCompare(b),
  );
}

/**
 * Reads an item's newest prices from the market release, as the site serves
 * its files: none when the release has none for it.
 */
export async function pricesOf(
  version: string,
  item: string,
): Promise<Price[]> {
  const response = await fetch(
    `/data/market/${version}/items/${encodeURIComponent(item)}.json`,
  );
  return response.ok
    ? (((await response.json()) as {prices?: Price[]}).prices ?? [])
    : [];
}

/** Items' newest prices, as a page reads them: each item once, kept as it arrives. */
export class ItemPrices {
  /** Each item's prices, once read; an item whose file could not be read has none. */
  readonly prices = new SvelteMap<string, Price[]>();
  /** The items whose prices are still being read. */
  readonly reading = new SvelteSet<string>();

  /** Reads, from a market release, the prices of each item not read before. */
  read(release: string, items: Iterable<string>) {
    for (const item of items) {
      if (!this.prices.has(item) && !this.reading.has(item)) {
        this.reading.add(item);
        void pricesOf(release, item)
          .catch(() => [])
          .then(found => {
            this.prices.set(item, found);
            this.reading.delete(item);
          });
      }
    }
  }
}

/** Keeps each pair of currencies' newest rate. */
export function newestRates(rates: readonly Rate[]): Rate[] {
  const newest = new Map<string, Rate>();
  for (const rate of rates) {
    const pair = `${rate.from_currency}/${rate.to_currency}`;
    if (rate.date >= (newest.get(pair)?.date ?? '')) {
      newest.set(pair, rate);
    }
  }
  return [...newest.values()];
}

/**
 * Returns how many of one currency make one of another: from a rate between
 * the two, either way round, or through a third currency both have a rate
 * with, as the European Central Bank gives every rate against the euro.
 */
function rateBetween(
  from: string,
  to: string,
  rates: readonly Rate[],
): number | undefined {
  const known = new Map<string, Map<string, number>>();
  const add = (a: string, b: string, rate: number) =>
    known.set(a, (known.get(a) ?? new Map()).set(b, rate));
  for (const rate of rates) {
    const value = Number(rate.rate);
    if (value > 0) {
      add(rate.from_currency, rate.to_currency, value);
      add(rate.to_currency, rate.from_currency, 1 / value);
    }
  }
  const direct = known.get(from)?.get(to);
  if (direct !== undefined) {
    return direct;
  }
  for (const [through, rate] of known.get(from) ?? []) {
    const onward = known.get(through)?.get(to);
    if (onward !== undefined) {
      return rate * onward;
    }
  }
  return undefined;
}

/**
 * Converts an amount into another currency at the rates given, as it is
 * shown and never as it is kept; undefined when no rate links the two.
 */
export function convert(
  amount: number,
  from: string,
  to: string,
  rates: readonly Rate[],
): number | undefined {
  if (from === to) {
    return amount;
  }
  const rate = rateBetween(from, to, rates);
  return rate === undefined ? undefined : amount * rate;
}

/** The currencies an amount in any of the given ones can be shown in. */
export function convertible(rates: readonly Rate[]): string[] {
  return [
    ...new Set(rates.flatMap(rate => [rate.from_currency, rate.to_currency])),
  ].sort();
}

/** One line of a history: one vendor's price in one finish and currency, by day. */
export interface Series {
  vendor: string;
  finish: string;
  currency: string;
  /** Each day's lowest price, oldest first. */
  days: Array<{date: string; amount: number}>;
}

/**
 * Groups a product's prices by vendor, finish, and currency, each day's
 * lowest price in each, oldest first.
 */
export function series(points: readonly Point[]): Series[] {
  const lines = new Map<string, Series & {lowest: Map<string, number>}>();
  for (const point of points) {
    const key = [point.vendor, point.finish, point.currency].join('\u0000');
    const line = lines.get(key) ?? {
      vendor: point.vendor,
      finish: point.finish,
      currency: point.currency,
      days: [],
      lowest: new Map<string, number>(),
    };
    const amount = Number(point.price);
    line.lowest.set(
      point.date,
      Math.min(amount, line.lowest.get(point.date) ?? amount),
    );
    lines.set(key, line);
  }
  return [...lines.values()]
    .map(({lowest, ...line}) => ({
      ...line,
      days: [...lowest]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([date, amount]) => ({date, amount})),
    }))
    .sort(
      (a, b) =>
        a.vendor.localeCompare(b.vendor) ||
        a.finish.localeCompare(b.finish) ||
        a.currency.localeCompare(b.currency),
    );
}

/**
 * The first day a reader asked a history to start on, as the service takes
 * it: a calendar date written `YYYY-MM-DD`, or none for anything else.
 */
export function firstDay(asked: string | null): string | undefined {
  const day = /^\d{4}-\d{2}-\d{2}$/.test(asked ?? '')
    ? new Date(`${asked}T00:00:00Z`)
    : undefined;
  return day && day.toISOString().startsWith(asked!) ? asked! : undefined;
}
