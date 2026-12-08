/**
 * The collection as the website shows it: lots read from the local database,
 * cards added from list text or from a `collection.csv` file, and the same
 * file written back out.
 *
 * A lot's quantity is never written. Copies come and go only through ledger
 * transactions, which the core applies on the device and sync sends on.
 */
import type {ResolvedList} from 'riffle-core';
import type {SearchData} from './catalog.ts';
import {readCsv, writeCsv} from './csv.ts';

/** A lot as the local database holds it. */
export interface Holding {
  product_id: string;
  market: string;
  finish?: string;
  lang?: string;
  condition?: string;
  note?: string;
  proxy: boolean;
  source: string;
}

/** One ledger transaction, as the core is given it. */
export interface Transaction {
  date: string;
  kind: 'acquire' | 'dispose';
  source: string;
  entries: Array<{holding_id: string; qty: number}>;
  holdings?: Array<Holding & {id: string}>;
}

/** The columns of `collection.csv`: one row for each lot, every optional field a column. */
export const columns = [
  'holding_id',
  'product_id',
  'name',
  'set',
  'number',
  'quantity',
  'finish',
  'lang',
  'condition',
  'market',
  'proxy',
  'note',
  'source',
] as const;

/** What happened to one line or row that was brought in. */
export interface Matched {
  line: number;
  text: string;
  status: 'matched' | 'unmatched';
  product_id?: string;
}

const today = () => new Date().toISOString().slice(0, 10);

/** Describes the printing a lot holds, for the page and for the file. */
export function describe(product: string, data: SearchData[]) {
  for (const each of data) {
    const item = each.itemOf.get(product);
    if (item) {
      const printing = each.products.find(p => p.product_id === product);
      const set = printing?.set_code ?? '';
      const number = printing?.collector_number ?? '';
      return {
        item,
        name: each.itemNames.get(item) ?? item,
        set,
        number,
        // The set and number as a reader writes them, leaving out either one the data lacks.
        code: [set, number].filter(Boolean).join(' '),
      };
    }
  }
  return undefined;
}

/** The printing a resolved line names, or else its item's first printing. */
export function printingOf(
  {item_id, product_id}: ResolvedList['entries'][number],
  data: SearchData,
): string | undefined {
  return (
    product_id ?? data.products.find(p => p.item_id === item_id)?.product_id
  );
}

/**
 * Turns resolved list text into one acquisition for each line that names a
 * printing, or an item whose first printing then stands for it.
 */
export function acquisitions(
  resolved: ResolvedList,
  data: SearchData,
  source: string,
  newId: () => string,
): {transactions: Transaction[]; report: Matched[]} {
  const transactions: Transaction[] = [];
  const report: Matched[] = [];
  for (const line of resolved.entries) {
    const {entry} = line;
    const product = printingOf(line, data);
    report.push({
      line: entry.line,
      text: entry.input,
      status: product ? 'matched' : 'unmatched',
      product_id: product,
    });
    if (product) {
      const id = newId();
      transactions.push({
        date: today(),
        kind: 'acquire',
        source,
        entries: [{holding_id: id, qty: entry.count}],
        holdings: [
          {
            id,
            product_id: product,
            market: 'paper',
            finish: entry.finish ?? 'nonfoil',
            proxy: false,
            source,
          },
        ],
      });
    }
  }
  return {transactions, report};
}

/** Adds copies to a lot, or takes them from it. */
export function change(holding: string, qty: number): Transaction {
  return {
    date: today(),
    kind: qty > 0 ? 'acquire' : 'dispose',
    source: 'hand',
    entries: [{holding_id: holding, qty}],
  };
}

/** Writes the lots as `collection.csv`. */
export function toCsv(
  lots: Array<{id: string; quantity?: number; record: Holding}>,
  data: SearchData[],
): string {
  return writeCsv(
    columns,
    lots.map(({id, quantity, record}) => {
      const printing = describe(record.product_id, data);
      return {
        holding_id: id,
        product_id: record.product_id,
        name: printing?.name,
        set: printing?.set,
        number: printing?.number,
        quantity: quantity ?? 0,
        finish: record.finish,
        lang: record.lang,
        condition: record.condition,
        market: record.market,
        proxy: record.proxy ? 'true' : 'false',
        note: record.note,
        source: record.source,
      };
    }),
  );
}

/**
 * Reads a `collection.csv` file as list text, one line for each row, so the
 * core matches each row by its printing, or by its name when the printing is
 * not known. A row whose `product_id` the release holds keeps that printing.
 */
export function csvAsListText(
  text: string,
  data: SearchData,
): {listText: string; products: Map<number, string>} {
  const products = new Map<number, string>();
  const lines = readCsv(text).map((row, at) => {
    if (row.product_id && data.itemOf.has(row.product_id)) {
      products.set(at + 1, row.product_id);
    }
    const printing = row.set && row.number ? ` (${row.set}) ${row.number}` : '';
    const foil = row.finish && row.finish !== 'nonfoil' ? ' *F*' : '';
    return `${Number(row.quantity) || 1} ${row.name}${printing}${foil}`;
  });
  return {listText: lines.join('\n'), products};
}
