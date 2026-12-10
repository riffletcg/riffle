/**
 * The collection as the website shows it: lots read from the local database,
 * or kept in the tab for a signed-out price check; cards brought in from list
 * text, a list file, or a collection file, which the core reads as
 * `collection.csv` or as another app's export; what the lots are worth; money
 * paid and got for copies, and the gains it makes; and the lots written out
 * as `collection.csv` by the core.
 *
 * A lot's row is the core's: what its copies share, as `collection.csv` names
 * it, and when it was first saved, so a lot the site opens and one the core
 * opens, as an import or the scanner does, are read alike everywhere. The
 * site keeps the product it matched beside it, with the market and whether
 * the copies are proxies.
 *
 * A lot's quantity is never written. Copies come and go only through ledger
 * transactions, which the core applies on the device and sync sends on.
 *
 * Matching cards, naming printings, importing, and writing the file read a
 * game's search dataset or the core, so they run in the core's worker
 * (`collectionCalls`), which downloads each dataset once and keeps it there.
 */
import type {
  Alternative,
  Collection,
  Lot as FileLot,
  Holding as FileHolding,
  Imported,
  Moment,
  Printing,
  ProductRow,
  Record as Row,
  ResolvedEntry,
  ResolvedList,
} from 'riffle-core';
import {loadSearchData, type SearchData} from './catalog.ts';
import {coreWorker, loadCore, workers, type Core} from './core.ts';
import {games} from './games.ts';
import {inMarket, lowestSell, type Price} from './prices.ts';
import type {Change} from './saved.ts';

export type {Printing};

/** A lot's row, as the local database holds it. */
export interface LotRecord {
  /** What the copies share: their printing, finish, and condition, as `collection.csv` writes them. */
  holding: FileHolding;
  /** When the lot was first saved, in RFC 3339. */
  first_saved: string;
  /** When the lot last changed, in RFC 3339. */
  last_changed: string;
  /** The product the site matched; absent from a lot the core opened, which names only its printing. */
  product_id?: string;
  /** Where the copies are played, such as `paper`; a lot that names none is paper. */
  market?: string;
  proxy?: boolean;
  /** How the copies came in: `hand`, `import`, or the scanner's. */
  source?: string;
  note?: string;
}

/** A lot with the copies it holds, as the page shows it. */
export interface Lot {
  id: string;
  quantity?: number;
  record: LotRecord;
}

/**
 * One line of a ledger transaction: copies added to a lot or taken from it,
 * or money posted to an account, as `core/contracts/sync/README.md` says.
 */
export interface Entry {
  holding_id?: string;
  qty?: number;
  account_id?: string;
  /** A decimal written as text, never a number, so it is kept exactly. */
  amount?: string;
  currency?: string;
}

/** One ledger transaction, as the core is given it. */
export interface Transaction {
  date: string;
  kind: 'acquire' | 'dispose';
  source: string;
  entries: Entry[];
  /** The lots it opens. */
  holdings?: Array<LotRecord & {id: string}>;
}

/**
 * A card a line or row could be, when its words fit more than one: the item,
 * and the printing it would be added as.
 */
export interface Fit {
  item_id: string;
  product_id: string;
  printing: Printing;
}

/** A printing a line could be added as, when its words fit more than one. */
export interface Choice extends Fit {
  /** The acquisition that adds the line's copies as this printing. */
  transaction: Transaction;
}

/** What happened to one line or row that was brought in. */
export interface Matched {
  line: number;
  text: string;
  /** Matched to a printing; fitting several, which wait for a choice; or matched to none. */
  status: 'matched' | 'choose' | 'unmatched';
  product_id?: string;
  /** The printing matched, as a reader names it. */
  printing?: Printing;
  /** The printings the line fits, when it fits several; the core's warning says why. */
  choices?: Choice[];
  /** The core's warnings about the line, such as one fitting several printings. */
  problems?: Array<{code: string; params?: Record<string, unknown>}>;
}

/** The money paid for copies added, or got for copies taken. */
export interface Paid {
  /** The whole amount, a decimal of zero or more, written as text. */
  amount: string;
  currency: string;
}

/**
 * The account a price is posted against: the money the person paid or was
 * paid, so each transaction that states money balances, as the core asks.
 */
export const moneyAccount = 'cash';

const today = () => new Date().toISOString().slice(0, 10);

/** This moment, as the core is given one: the time and how far east of UTC it is. */
export function now(time = new Date()): Moment {
  return {
    milliseconds: time.getTime(),
    utc_offset: -time.getTimezoneOffset() * 60,
  };
}

const hex = (bytes: Uint8Array) =>
  Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');

/**
 * Makes a lot's id: a version 7 UUID (RFC 9562), whose first 48 bits are the
 * time it was made in milliseconds, as `collection.csv` asks of a lot's id.
 */
export function newLotId(now = Date.now()): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  let time = now;
  for (let at = 5; at >= 0; at--) {
    bytes[at] = time % 256;
    time = Math.floor(time / 256);
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const text = hex(bytes);
  return [
    text.slice(0, 8),
    text.slice(8, 12),
    text.slice(12, 16),
    text.slice(16, 20),
    text.slice(20),
  ].join('-');
}

const version7 =
  /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

/** The time a version 7 UUID was made, in milliseconds, or nothing for another id. */
export function madeAt(id: string): number | undefined {
  return version7.test(id)
    ? parseInt(id.slice(0, 8) + id.slice(9, 13), 16)
    : undefined;
}

const productIndex = new WeakMap<SearchData, Map<string, ProductRow>>();

/** A dataset's printing by its id, from an index made once for each dataset. */
function productRow(data: SearchData, product: string) {
  if (!productIndex.has(data)) {
    productIndex.set(
      data,
      new Map(data.products.map(each => [each.product_id, each])),
    );
  }
  return productIndex.get(data)!.get(product);
}

/**
 * Describes a product as `collection.csv` names a printing: its game, card id,
 * name, set, edition, number, art variation, pitch, and a Magic printing's
 * frame, border, and promo, as the release holds them, in a language.
 */
export function describe(
  product: string,
  data: SearchData,
  language = 'en',
): Printing | undefined {
  const row = productRow(data, product);
  if (!row) {
    return undefined;
  }
  return {
    game: data.game,
    ...(row.card_id ? {card_id: row.card_id} : {}),
    name: data.itemNames.get(row.item_id) ?? row.item_id,
    set_code: row.set_code,
    ...(row.edition ? {edition: row.edition} : {}),
    ...(row.collector_number ? {collector_number: row.collector_number} : {}),
    ...(row.art_variation ? {art_variation: row.art_variation} : {}),
    ...(row.pitch ? {pitch: row.pitch} : {}),
    language,
    ...marksOf(row),
  };
}

/** A Magic printing's frame, border, and promo, as the release's product row gives them; none for a game that prints none. */
export function marksOf({frame, border, promo}: ProductRow) {
  return {
    ...(frame ? {frame} : {}),
    ...(border ? {border} : {}),
    ...(promo === undefined ? {} : {promo}),
  };
}

/**
 * The product a printing is, matched as the core matches a collection row:
 * by its set and number, and by its edition and art variation where its game
 * prints them; absent when no printing of the dataset is it.
 */
export function productOf(printing: Printing, data: SearchData) {
  return data.products.find(
    product =>
      product.set_code === printing.set_code.toUpperCase() &&
      product.collector_number === (printing.collector_number ?? '') &&
      product.edition === printing.edition &&
      product.art_variation === printing.art_variation,
  )?.product_id;
}

/**
 * How many printings there are among some, two being one printing when the
 * core says they are: a frame, a border, and a promo describe a printing but
 * never tell two apart, so a scanned copy and a typed one are one printing.
 */
export function printingCount(
  core: Pick<Core, 'is_same_printing'>,
  printings: readonly Printing[],
): number {
  // Every game prints a name that tells its printings apart, so each printing
  // is compared only with those of its name.
  const byName = Map.groupBy(printings, printing => printing.name);
  return [...byName.values()].reduce((count, named) => {
    const distinct: Printing[] = [];
    for (const printing of named) {
      if (!distinct.some(each => core.is_same_printing(each, printing))) {
        distinct.push(printing);
      }
    }
    return count + distinct.length;
  }, 0);
}

/** The product a lot holds: the one the site kept beside it, or else the one its printing is. */
export const lotProduct = (record: LotRecord, data: SearchData) =>
  record.product_id ?? productOf(record.holding.printing, data);

/** The printing a resolved line names, or else its item's first printing. */
export function lineProduct(
  {item_id, product_id}: {item_id?: string; product_id?: string},
  data: SearchData,
): string | undefined {
  return (
    product_id ?? data.products.find(p => p.item_id === item_id)?.product_id
  );
}

/** The cards a line or row fits, each as the printing it would be added as in a language, of those the dataset has a printing of. */
function fitsOf(
  alternatives: Array<Pick<Alternative, 'item_id' | 'product_id'>>,
  data: SearchData,
  language?: string,
): Fit[] {
  return alternatives.flatMap(alternative => {
    const product = lineProduct(alternative, data);
    const printing = product && describe(product, data, language);
    return printing
      ? [{item_id: alternative.item_id, product_id: product, printing}]
      : [];
  });
}

// A finish as `collection.csv` writes it, and as prices name it.
const fileFinish = (finish?: string) =>
  !finish || finish === 'nonfoil' ? 'normal' : finish;
const priceFinish = (finish: string) =>
  finish === 'normal' ? 'nonfoil' : finish;

/** A new lot of a printing: what its copies share, and when it was saved. */
export function newLot(
  id: string,
  holding: FileHolding,
  product_id: string,
  source: string,
): LotRecord & {id: string} {
  const saved = new Date().toISOString();
  return {
    id,
    holding,
    first_saved: saved,
    last_changed: saved,
    product_id,
    market: 'paper',
    proxy: false,
    source,
  };
}

/** One acquisition that opens a lot of a printing with copies in it. */
function acquisition(
  holding: FileHolding,
  product: string,
  count: number,
  source: string,
  newId: () => string,
): Transaction {
  const id = newId();
  return {
    date: today(),
    kind: 'acquire',
    source,
    entries: [{holding_id: id, qty: count}],
    holdings: [newLot(id, holding, product, source)],
  };
}

/**
 * The holding a resolved line's copies share as a product: the row's own, as
 * a collection file names it, when the line was matched to that product, and
 * else the product's printing with the line's finish and the row's language
 * and condition.
 */
type HoldingOf = (line: ResolvedEntry, product: string) => FileHolding;

/**
 * Turns resolved lines into one acquisition for each line that names a
 * printing, or an item whose first printing then stands for it. A line whose
 * words fit several printings or items waits for a choice: it is reported
 * with an acquisition for each.
 */
function acquisitions(
  resolved: ResolvedList,
  data: SearchData,
  source: string,
  newId: () => string,
  holdingOf: HoldingOf,
): {transactions: Transaction[]; report: Matched[]} {
  const transactions: Transaction[] = [];
  const report: Matched[] = [];
  for (const [at, line] of resolved.entries.entries()) {
    const {entry} = line;
    const problems = (resolved.problems ?? []).filter(
      problem => problem.path === `/entries/${at}`,
    );
    const fits = line.product_id ? [] : (line.alternatives ?? []);
    const chosen = (product: string) =>
      acquisition(
        holdingOf(line, product),
        product,
        entry.count,
        source,
        newId,
      );
    if (fits.length) {
      report.push({
        line: entry.line,
        text: entry.input,
        status: 'choose',
        problems,
        choices: fitsOf(fits, data).map(fit => ({
          ...fit,
          transaction: chosen(fit.product_id),
        })),
      });
    } else {
      const product = lineProduct(line, data);
      report.push({
        line: entry.line,
        text: entry.input,
        status: product ? 'matched' : 'unmatched',
        product_id: product,
        printing: product ? describe(product, data) : undefined,
      });
      if (product) {
        transactions.push(chosen(product));
      }
    }
  }
  return {transactions, report};
}

/** Says whether a decimal written as text is zero. */
const isZero = (amount: string) => !/[1-9]/.test(amount);

/** A decimal written as text, with its sign turned. */
const negated = (amount: string) =>
  amount.startsWith('-')
    ? amount.slice(1)
    : isZero(amount)
      ? amount
      : `-${amount}`;

/**
 * Adds copies to a lot, or takes them from it. With a price, the lot's line
 * states what the copies cost or what was got for them, and a line of the
 * money account balances it, as the core asks of a transaction that states
 * money.
 */
export function change(
  holding: string,
  qty: number,
  paid?: Paid,
  date = today(),
): Transaction {
  const amount = paid && (qty > 0 ? paid.amount : negated(paid.amount));
  return {
    date,
    kind: qty > 0 ? 'acquire' : 'dispose',
    source: 'hand',
    entries: amount
      ? [
          {holding_id: holding, qty, amount, currency: paid.currency},
          {
            account_id: moneyAccount,
            amount: negated(amount),
            currency: paid.currency,
          },
        ]
      : [{holding_id: holding, qty}],
  };
}

/** The changes that write transactions to the ledger, to be applied together. */
export function ledgerChanges(transactions: readonly Transaction[]): Change[] {
  return transactions.map(transaction => ({
    entity: 'ledger_transactions',
    operation: transaction.kind,
    fields: transaction,
  }));
}

/**
 * Applies ledger transactions to lots kept in the tab, as the core applies
 * them to the local database: a transaction opens the lots it names, and each
 * entry adds its copies to a lot or takes them away. A lot left with no
 * copies stays, with none, as the ledger keeps it.
 */
export function applied(
  lots: readonly Lot[],
  transactions: readonly Transaction[],
): Lot[] {
  const kept = new Map(lots.map(lot => [lot.id, lot]));
  for (const {entries, holdings = []} of transactions) {
    for (const {id, ...record} of holdings) {
      kept.set(id, {id, quantity: 0, record});
    }
    for (const {holding_id, qty} of entries) {
      const lot = holding_id && kept.get(holding_id);
      if (lot && qty) {
        kept.set(holding_id, {...lot, quantity: (lot.quantity ?? 0) + qty});
      }
    }
  }
  return [...kept.values()];
}

/**
 * Transactions kept in the tab, as the local database gives its rows: each
 * with an id in the order it was made, so the core replays them as made.
 */
export function ledgerRows(transactions: readonly Transaction[]): Row[] {
  return transactions.map((transaction, at) => ({
    id: `tab-${String(at).padStart(8, '0')}`,
    version: 1,
    record: JSON.stringify(transaction),
    pending: false,
  }));
}

/** The product and item a lot holds copies of, as the site matched them. */
export interface Matching {
  product_id: string;
  item_id: string;
  /** The product's frame, border, and promo, as the release gives them. */
  marks: ReturnType<typeof marksOf>;
}

/**
 * The printing a lot holds, as the site shows it: its own, with the frame,
 * border, and promo of the product it was matched to, as the release gives
 * them, so a lot saved before the release carried them shows them too.
 */
export const shownPrinting = (lot: Lot, match?: Matching): Printing => ({
  ...lot.record.holding.printing,
  ...match?.marks,
});

/** What a collection is worth in one currency, and each lot's part of it. */
export interface Worth {
  /**
   * Each lot's value by its id: its copies at the price it is valued at, or
   * undefined when no vendor in its market sells its printing. A proxy is
   * not valued, so it is not here.
   */
  lots: Map<string, number | undefined>;
  /** The lots' values added up, leaving out those that are unknown. */
  total: number;
  /** How many lots have no price, so their value is unknown, never zero. */
  unknown: number;
}

/**
 * Values each lot at the lowest price a vendor in the lot's market sells its
 * printing for in the lot's finish, in the condition `lowestSell` values a
 * copy in.
 */
export function worth(
  lots: readonly Lot[],
  matched: ReadonlyMap<string, Matching | undefined>,
  prices: ReadonlyMap<string, readonly Price[]>,
  vendors: Record<string, {market: string}>,
  currency: string,
): Worth {
  const valued = new Map<string, number | undefined>();
  for (const {id, quantity = 0, record} of lots) {
    if (!record.proxy) {
      const match = matched.get(id);
      const market = record.market ?? 'paper';
      const sold = inMarket(
        (match && prices.get(match.item_id)) || [],
        vendors,
        market,
      );
      const price =
        match &&
        lowestSell(sold, {
          product_id: match.product_id,
          currency,
          finish: priceFinish(record.holding.finish),
        });
      valued.set(id, price === undefined ? undefined : price * quantity);
    }
  }
  const known = [...valued.values()].filter(value => value !== undefined);
  return {
    lots: valued,
    total: known.reduce((sum, value) => sum + value, 0),
    unknown: valued.size - known.length,
  };
}

/** A ledger date as a time: the start of its day. */
const dayStart = (date: string) => `${date}T00:00:00Z`;

/**
 * Turns lots into the lots `collection.csv` is written from: each lot's
 * holding as it is, its printing's card id, edition, and art variation among
 * it. A lot was last changed when its row says, or on the day of the last
 * transaction naming it, whichever is later.
 */
export function fileLots(
  lots: readonly Lot[],
  ledger: readonly Transaction[] = [],
): FileLot[] {
  return lots.flatMap(({id, quantity = 0, record}) => {
    const days = ledger
      .filter(each => each.entries.some(entry => entry.holding_id === id))
      .map(each => dayStart(each.date));
    return quantity > 0
      ? [
          {
            id,
            holding: record.holding,
            quantity,
            first_saved: record.first_saved,
            last_changed: [record.last_changed, ...days].sort().at(-1)!,
          },
        ]
      : [];
  });
}

/** How a file brought in is read: as list text, or as a collection file. */
export type Reading = 'list' | 'collection';

/**
 * Says how a file is read: a CSV file as a collection file, which the core
 * reads as `collection.csv` or as the export of another app it knows, and any
 * other as list text. An empty file is read as neither.
 */
export function readingOf(name: string, text: string): Reading | undefined {
  if (!text.trim()) {
    return undefined;
  }
  return /\.csv$/i.test(name) ? 'collection' : 'list';
}

/** What text brought in became: a transaction for each line it matched, and what each line matched. */
export interface Brought {
  transactions: Transaction[];
  report: Matched[];
}

/** The lines of a file the core's problems name. */
const linesOf = (problems: ReadonlyArray<{path: string}>) =>
  problems.flatMap(({path}) => {
    const line = Number(/^\/lines\/(\d+)$/.exec(path)?.[1]);
    return line ? [line] : [];
  });

/**
 * Adds each line nothing was matched from to what was matched, the file's own
 * text shown for it, and puts the lines in order.
 */
function reported(
  matched: Matched[],
  unread: number[],
  text: string,
): Matched[] {
  const lines = text.split(/\r?\n/);
  const report = new Map(matched.map(line => [line.line, line]));
  for (const line of unread) {
    if (!report.has(line)) {
      report.set(line, {
        line,
        text: (lines[line - 1] ?? '').trim(),
        status: 'unmatched',
      });
    }
  }
  return [...report.values()].sort((a, b) => a.line - b.line);
}

/**
 * Brings in one game's cards from text typed by hand or read from a file of
 * list text: one acquisition for each line that names a card. Every line is
 * reported, those the core could not read among those not matched.
 */
export function bringIn(
  core: Core,
  game: string,
  data: SearchData,
  text: string,
  how: 'list' | 'hand',
  newId: () => string,
): Brought {
  const read = core.parse_list(game, text);
  const resolved = data.index.resolve_list(read);
  const made = acquisitions(
    resolved,
    data,
    how === 'hand' ? 'hand' : 'import',
    newId,
    ({entry}, product) => ({
      printing: describe(product, data)!,
      finish: fileFinish(entry.finish),
    }),
  );
  return {
    transactions: made.transactions,
    report: reported(made.report, linesOf(read.problems ?? []), text),
  };
}

/**
 * Brings in a collection file the core read: one acquisition for each row
 * that names a card, matched in its own game's search dataset, with the
 * row's holding as the file wrote it. A row of a game this device has no
 * dataset for is reported as not matched.
 */
export function bringCollection(
  collection: Collection,
  data: Partial<Record<string, SearchData>>,
  text: string,
  newId: () => string,
): Brought {
  const rows = new Map(
    (collection.rows ?? []).map(row => [row.line, row] as const),
  );
  const transactions: Transaction[] = [];
  const matched: Matched[] = [];
  for (const game of new Set(
    [...rows.values()].map(row => row.holding.printing.game),
  )) {
    const each = data[game];
    if (each) {
      const resolved = each.index.match_collection(collection);
      const made = acquisitions(
        resolved,
        each,
        'import',
        newId,
        (line, product) => {
          const {holding} = rows.get(line.entry.line)!;
          return product === line.product_id
            ? holding
            : {
                ...holding,
                printing: describe(product, each, holding.printing.language)!,
              };
        },
      );
      transactions.push(...made.transactions);
      matched.push(...made.report);
    }
  }
  // A header no layout fits is the first line's failure; a column no layout
  // reads is left out of every row, which is no row's.
  const unread = [
    ...(collection.layout ? [] : [1]),
    ...linesOf(
      (collection.problems ?? []).filter(
        problem => problem.code !== 'collection.column_unknown',
      ),
    ),
    ...[...rows.values()]
      .filter(row => !data[row.holding.printing.game])
      .map(row => row.line),
  ];
  return {transactions, report: reported(matched, unread, text)};
}

/** The search datasets this device can read from a release, by game: every game's, or those named. */
async function datasets(
  release: string,
  named = Object.keys(games),
): Promise<Partial<Record<string, SearchData>>> {
  const read = await Promise.all(
    named.map(async game => [
      game,
      await loadSearchData(game, release).catch(() => undefined),
    ]),
  );
  return Object.fromEntries(read.filter(([, data]) => data !== undefined));
}

/**
 * Matches lots to the products and items they hold: the product the site
 * kept beside a lot, or else the one its printing is, in its game's dataset.
 * A lot no dataset holds is left out.
 */
async function matching(
  release: string,
  lots: Array<Pick<Lot, 'id' | 'record'>>,
): Promise<Record<string, Matching>> {
  const data = await datasets(release, [
    ...new Set(lots.map(lot => lot.record.holding.printing.game)),
  ]);
  return Object.fromEntries(
    lots.flatMap(({id, record}) => {
      const each = data[record.holding.printing.game];
      const product = each && lotProduct(record, each);
      const row = product && productRow(each, product);
      return row
        ? [
            [
              id,
              {
                product_id: row.product_id,
                item_id: row.item_id,
                marks: marksOf(row),
              },
            ],
          ]
        : [];
    }),
  );
}

/**
 * Names the printings of some products, each one the dataset of any game, or
 * of a game named, holds, as `collection.csv` names a printing. Naming none
 * reads the datasets ahead of need.
 */
async function printings(
  release: string,
  products: string[],
  named?: string[],
): Promise<Record<string, Printing>> {
  const data = Object.values(await datasets(release, named));
  return Object.fromEntries(
    products.flatMap(product => {
      const each = data.find(one => one?.itemOf.has(product));
      const printing = each && describe(product, each);
      return printing ? [[product, printing]] : [];
    }),
  );
}

/** Brings in cards from text: one game's from list text, or every game's a collection file holds. */
async function bring(
  game: string,
  release: string,
  text: string,
  how: Reading | 'hand',
): Promise<Brought> {
  const core = await loadCore();
  if (how === 'collection') {
    return bringCollection(
      core.read_collection(text),
      await datasets(release),
      text,
      newLotId,
    );
  }
  return bringIn(
    core,
    game,
    await loadSearchData(game, release),
    text,
    how,
    newLotId,
  );
}

/**
 * What importing a collection file of a game would do, read and matched as
 * `importFile` reads and matches it, with nothing kept: its layout, the
 * counts of its rows, and its warnings.
 */
async function previewFile(
  database: string,
  game: string,
  release: string,
  text: string,
  currency: string | undefined,
): Promise<Imported> {
  const data = await loadSearchData(game, release);
  return data.index.preview_import(database, text, currency);
}

/**
 * Imports a collection file of a game into the local database, matched
 * against the game's search dataset, as one transaction the core keeps with
 * the import and each row's outcome. A file that names no currency, such as
 * Moxfield's or Archidekt's, keeps its prices per copy only when the person
 * names one.
 */
async function importFile(
  database: string,
  game: string,
  release: string,
  text: string,
  name: string,
  currency: string | undefined,
  at: Moment,
): Promise<Imported> {
  const data = await loadSearchData(game, release);
  return data.index.import_collection(database, text, name, currency, at);
}

/** Matches an import's rows that matched nothing, or more than one card, again, against a release. */
async function rerunImport(
  database: string,
  importId: string,
  game: string,
  release: string,
  at: Moment,
): Promise<Imported> {
  const data = await loadSearchData(game, release);
  return data.index.rerun_import(database, importId, [], at);
}

/** Matches an import's row that fit several cards to the card and printing the person chose. */
async function settleImport(
  database: string,
  game: string,
  release: string,
  row: Pick<ImportRowRecord, 'import_id' | 'row'>,
  fit: Pick<Fit, 'item_id' | 'product_id'>,
  at: Moment,
): Promise<Imported> {
  const data = await loadSearchData(game, release);
  return data.index.settle_import_row(
    database,
    row.import_id,
    row.row,
    fit.item_id,
    fit.product_id,
    at,
  );
}

/** The cards each of an import's rows that fits several could be, in the order of the rows given. */
async function importFits(
  game: string,
  release: string,
  rows: Alternative[][],
): Promise<Fit[][]> {
  const data = await loadSearchData(game, release);
  return rows.map(alternatives => fitsOf(alternatives, data));
}

/**
 * Every printing of an item in a game's search dataset but the one a lot
 * holds, each as the lot would hold it in its language, for its copies to be
 * moved to.
 */
async function itemPrintings(
  game: string,
  release: string,
  item: string,
  held: Printing,
): Promise<Fit[]> {
  const [core, data] = await Promise.all([
    loadCore(),
    loadSearchData(game, release),
  ]);
  return fitsOf(
    data.products.filter(product => product.item_id === item),
    data,
    held.language,
  ).filter(fit => !core.is_same_printing(fit.printing, held));
}

/** How many printings a collection's lots hold, as `printingCount` counts them. */
async function countPrintings(printings: Printing[]): Promise<number> {
  return printingCount(await loadCore(), printings);
}

/** Writes lots as `collection.csv`. */
async function collectionFile(
  lots: Lot[],
  ledger: Transaction[] = [],
): Promise<string> {
  const core = await loadCore();
  return core.collection_csv(fileLots(lots, ledger)).text;
}

/** What the core's worker answers for the collection page, besides the core's own functions. */
export const collectionCalls = {
  printings,
  matching,
  bring,
  previewFile,
  importFile,
  rerunImport,
  settleImport,
  importFits,
  itemPrintings,
  countPrintings,
  collectionFile,
};

type CollectionCalls = typeof collectionCalls;

/**
 * Asks the core's worker one of the collection's calls, or answers it on the
 * page where the browser has no workers.
 */
export function askCollection<K extends keyof CollectionCalls>(
  name: K,
  ...args: Parameters<CollectionCalls[K]>
): ReturnType<CollectionCalls[K]> {
  return (
    workers
      ? coreWorker()(name, args)
      : (collectionCalls[name] as (...args: unknown[]) => unknown)(...args)
  ) as ReturnType<CollectionCalls[K]>;
}

/** An import's row, as the core keeps it: the file it read, and when it was imported, run again, and undone. */
export interface ImportRecord {
  game: string;
  layout: string;
  file_name?: string;
  sha256: string;
  bytes: number;
  imported_at: string;
  release?: string;
  rerun_at?: string;
  undone_at?: string;
  problems?: Array<{code: string; params?: Record<string, unknown>}>;
}

/** What became of one row of an imported file, as the core keeps it. */
export interface ImportRowRecord {
  import_id: string;
  row: number;
  status: 'matched' | 'ambiguous' | 'unmatched' | 'unreadable' | 'other_game';
  raw?: {holding: FileHolding; quantity: number};
  problems?: Array<{code: string; params?: Record<string, unknown>}>;
  item_id?: string;
  product_id?: string;
  method?: string;
  alternatives?: Array<{item_id: string; name: string; product_id?: string}>;
  transaction_id?: string;
  /** What the row's copies are held as, where it is not the row as it was read: the printing matched or chosen. */
  holding?: FileHolding;
}

/**
 * Whether a person may settle an import's row to a card and printing they
 * choose: one that fit several cards waits for a choice, and a matched one
 * whose set and number fit several printings of its card may be corrected.
 */
export const choosable = (row: ImportRowRecord) =>
  row.status === 'ambiguous' ||
  (row.status === 'matched' &&
    Boolean(row.alternatives?.some(each => each.product_id)));

/** The statuses an import's rows can have, in the order a summary says them. */
export const rowStatuses = [
  'matched',
  'ambiguous',
  'unmatched',
  'unreadable',
  'other_game',
] as const satisfies ReadonlyArray<ImportRowRecord['status']>;

/** How many of an import's rows have each status. */
export function countsOf(
  rows: readonly ImportRowRecord[],
): Record<ImportRowRecord['status'], number> {
  return Object.fromEntries(
    rowStatuses.map(status => [
      status,
      rows.filter(row => row.status === status).length,
    ]),
  ) as Record<ImportRowRecord['status'], number>;
}
