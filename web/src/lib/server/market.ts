/**
 * The market release, as the card pages read it: each item's newest prices,
 * the vendors and their markets, the condition scales, and the exchange
 * rates. A product's history is the service's to give, and a page without it
 * still shows the release's prices.
 */
import {newestRates, type Point, type Price, type Rate} from '../prices.ts';
import {readJson, readTable, type Release} from './release.ts';
import {ask, type Caller} from './service.ts';

const dataset = 'market';

/** A price of a graded copy, as the market release's `graded_prices` table holds it. */
export interface GradedPrice {
  date: string;
  vendor: string;
  source: string;
  product_id: string;
  finish: string;
  grader: string;
  grade: string;
  currency: string;
  kind: string;
  price: string;
}

/** What a digital product costs to craft, as the market release's `craft_costs` table holds it. */
export interface CraftCost {
  product_id: string;
  finish: string;
  currency: string;
  cost: number;
  valid_from: string;
  valid_to: string | null;
}

/** An item's prices in the market release: each of its printings' newest day. */
export interface ItemMarket {
  release: Release;
  prices: Price[];
  graded: GradedPrice[];
  craft: CraftCost[];
}

/** Reads an item's prices, or nothing when the market release has none for it. */
export async function itemMarket(
  item: string,
): Promise<ItemMarket | undefined> {
  const found = await readJson<{
    prices?: Price[];
    graded_prices?: GradedPrice[];
    craft_costs?: CraftCost[];
  }>(dataset, `items/${encodeURIComponent(item)}.json`);
  return (
    found && {
      release: found.release,
      prices: found.data.prices ?? [],
      graded: found.data.graded_prices ?? [],
      craft: found.data.craft_costs ?? [],
    }
  );
}

/** A vendor, as a price names it. */
export interface Vendor {
  name: string;
  market: string;
}

/** The vendors, by their codes. */
export async function vendors(): Promise<Map<string, Vendor>> {
  const rows = (await readTable(dataset, 'vendors'))?.rows ?? [];
  return new Map(
    rows.map(row => [row.vendor, {name: row.name, market: row.market}]),
  );
}

/** A grade on a condition scale: its words, and its place on the scale, best first. */
export interface Grade {
  label: string;
  rank: number;
}

/** Every scale's grades, each by its scale and grade, as `scale/grade`. */
export async function grades(): Promise<Map<string, Grade>> {
  const rows = (await readTable(dataset, 'condition_scales'))?.rows ?? [];
  return new Map(
    rows.map(row => [
      `${row.scale}/${row.grade}`,
      {label: row.label, rank: Number(row.rank)},
    ]),
  );
}

/** The newest rate between each pair of currencies the release holds. */
export async function rates(): Promise<Rate[]> {
  const rows = (await readTable(dataset, 'rates'))?.rows ?? [];
  return newestRates(rows as unknown as Rate[]);
}

// A page waits this long for a product's history, and is shown without it
// after that, rather than wait as long as the service may take.
const historyWithin = 2_000;

/**
 * Asks the service for a product's sell prices by day, from a day on when
 * one is given, from which a page draws the lowest each day, or nothing when
 * it cannot answer in time: a page shows the release's prices without it.
 */
export async function history(
  caller: Caller,
  game: string,
  product: string,
  since?: string,
): Promise<Point[] | undefined> {
  const late = new Promise<undefined>(resolve =>
    AbortSignal.timeout(historyWithin).addEventListener('abort', () =>
      resolve(undefined),
    ),
  );
  const query = new URLSearchParams({kind: 'sell', ...(since ? {since} : {})});
  const answer = await Promise.race([
    ask<{points: Point[]}>(
      caller,
      `/games/${encodeURIComponent(game)}/products/${encodeURIComponent(product)}/history?${query}`,
      {area: 'market'},
    ),
    late,
  ]);
  return answer && 'data' in answer ? answer.data.points : undefined;
}
