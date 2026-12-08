/**
 * The list editor's own work, around the core's: a common edit made to the
 * text in one action, what changed between two versions, what a list lacks
 * from a collection and what finishing it costs, and the list written for
 * other programs and for print.
 * Reading the text, matching it, and checking it against a format are the
 * core's, asked in the page's core worker (`listCalls`), which keeps each
 * game's search dataset.
 */
import type {
  Check,
  Entry,
  ListText,
  ResolvedEntry,
  ResolvedList,
  Row,
} from 'riffle-core';
import {loadSearchData} from './catalog.ts';
import {lineProduct, lotProduct, type Lot} from './collection.ts';
import {loadCore} from './core.ts';
import {letter, wrap, type Sheet} from './download.ts';
import type {Game} from './games.ts';
import type {MessageKey} from './i18n.ts';
import {lowestSell, type Price} from './prices.ts';

/** The kinds of list a person keeps. */
export const kinds = ['deck', 'army', 'cube'] as const;
export type Kind = (typeof kinds)[number];

/** The format a list is checked against when the reader writes the format document. */
export const ownFormat = '+own';

/** One saved version of a list, as the local database keeps it. */
export interface SavedVersion {
  list_id: string;
  name: string;
  game: Game;
  kind: Kind;
  format: string;
  text: string;
  parent_version?: string;
  saved_at: string;
}

/** Who may read a saved list, as the service names it. */
export const visibilities = ['private', 'link', 'group', 'public'] as const;
export type Visibility = (typeof visibilities)[number];

/**
 * Where on the site a secret link opens the list it is to. The service shows
 * the link's token once, when it makes the link.
 */
export const linkPath = (token: string) =>
  `/lists/link/${encodeURIComponent(token)}`;

/** A list as the local database keeps it, apart from its versions: what others may read of it. */
export interface ListRow {
  name: string;
  game: Game;
  kind: Kind;
  format: string;
  visibility: Visibility;
  group_id?: string | null;
}

/** Changes the count on one line of the text, removing the line at zero. */
export function recount(text: string, entry: Entry, by: number): string {
  const lines = text.split('\n');
  const at = entry.line - 1;
  const count = entry.count + by;
  lines[at] = count > 0 ? lines[at].replace(/^(\s*)\d+/, `$1${count}`) : '';
  return lines.filter((line, index) => index !== at || line !== '').join('\n');
}

/** What changed from one version of a list to another, by name and section. */
export function compare(
  before: ListText,
  after: ListText,
): Array<{section: string; name: string; before: number; after: number}> {
  const counted = (list: ListText) => {
    const counts = new Map<string, number>();
    for (const entry of list.entries) {
      const key = `${entry.section}\t${entry.name}`;
      counts.set(key, (counts.get(key) ?? 0) + entry.count);
    }
    return counts;
  };
  const a = counted(before);
  const b = counted(after);
  return [...new Set([...a.keys(), ...b.keys()])]
    .filter(key => a.get(key) !== b.get(key))
    .sort()
    .map(key => {
      const [section, name] = key.split('\t');
      return {section, name, before: a.get(key) ?? 0, after: b.get(key) ?? 0};
    });
}

/** The section a line is in at the top, such as `main` for `main/lands`. */
const topOf = (section: string) => section.split('/')[0];

// Sections kept for thought rather than play.
const unplayed = new Set(['maybeboard']);

/** Says whether a section's cards are played, as a maybeboard's are not. */
export const inPlay = (section: string) => !unplayed.has(topOf(section));

/**
 * How many copies of each item a collection holds for one market, from its
 * lots and the item each holds, by the lot's id. A lot that names no market
 * is paper. A proxy is not a copy of the card, so it is not counted.
 */
export function ownedCounts(
  lots: readonly Lot[],
  itemOf: Map<string, string>,
  market: string,
): Map<string, number> {
  const owned = new Map<string, number>();
  for (const {id, quantity = 0, record} of lots) {
    const item = itemOf.get(id);
    const held = record.market ?? 'paper';
    if (item && held === market && !record.proxy && quantity > 0) {
      owned.set(item, (owned.get(item) ?? 0) + quantity);
    }
  }
  return owned;
}

/** The cheapest copy of an item one of the vendors sells, and which vendor sells it. */
export interface Offer {
  vendor: string;
  price: number;
}

/** One line of a list with what the collection holds of it and what the rest costs. */
export interface FinishedLine {
  line: number;
  name: string;
  item_id?: string;
  count: number;
  owned: number;
  lacking: number;
  /** The cheapest copy for sale, when any vendor sells one. */
  offer?: Offer;
}

/** What one vendor would charge for every card a list lacks that it sells. */
export interface Basket {
  vendor: string;
  cost: number;
  /** Whether the vendor sells every card the list lacks. */
  complete: boolean;
}

/**
 * The cheapest copy of an item any of the vendors sells in a currency, in any
 * printing or finish, by the rule a copy is valued by.
 */
function cheapest(
  prices: readonly Price[],
  currency: string,
  vendors: readonly string[],
): Offer | undefined {
  let found: Offer | undefined;
  for (const vendor of vendors) {
    const price = lowestSell(prices, {currency, vendor});
    if (price && (!found || price < found.price)) {
      found = {vendor, price};
    }
  }
  return found;
}

/**
 * What a list lacks from a collection and what finishing it costs in one
 * currency. The copies held of an item go to its lines in the order of the
 * list, so one copy is never counted twice. Each lacking line is priced at the
 * cheapest copy any vendor sells; each vendor is also priced for buying
 * everything from it, the vendors that sell every lacking card first.
 */
export function finish(
  entries: ResolvedEntry[],
  owned: Map<string, number>,
  prices: Map<string, Price[]>,
  currency: string,
) {
  const left = new Map(owned);
  const of = (item?: string) => (item && prices.get(item)) || [];
  const vendors = [
    ...new Set([...prices.values()].flat().map(price => price.vendor)),
  ].sort();
  const lines: FinishedLine[] = entries
    .filter(({entry}) => inPlay(entry.section))
    .map(({entry, item_id}) => {
      const held = Math.min(entry.count, (item_id && left.get(item_id)) || 0);
      if (item_id) {
        left.set(item_id, (left.get(item_id) ?? 0) - held);
      }
      const lacking = entry.count - held;
      return {
        line: entry.line,
        name: entry.name,
        item_id,
        count: entry.count,
        owned: held,
        lacking,
        offer: lacking ? cheapest(of(item_id), currency, vendors) : undefined,
      };
    });
  const short = lines.filter(line => line.lacking);
  const costOf = (priced: Array<{lacking: number; offer?: Offer}>) =>
    priced.reduce(
      (sum, {lacking, offer}) => sum + (offer ? offer.price * lacking : 0),
      0,
    );
  const baskets: Basket[] = vendors
    .map(vendor => {
      const priced = short.map(line => ({
        lacking: line.lacking,
        offer: cheapest(of(line.item_id), currency, [vendor]),
      }));
      return {
        vendor,
        cost: costOf(priced),
        complete: priced.every(({offer}) => offer),
      };
    })
    .filter(basket => basket.cost > 0)
    .sort(
      (a, b) =>
        Number(b.complete) - Number(a.complete) ||
        a.cost - b.cost ||
        a.vendor.localeCompare(b.vendor),
    );
  return {
    lines,
    lacking: short.reduce((sum, line) => sum + line.lacking, 0),
    cost: costOf(short),
    /** Lacking lines no vendor sells a copy of in the currency. */
    unpriced: short.filter(line => !line.offer).length,
    baskets,
  };
}

/** A program a list can be written out for, and the games whose lists it reads. */
export interface Client {
  words: MessageKey;
  games: readonly Game[];
  file: string;
  write: (list: ListText) => string;
}

/** A line's printing, as `(SET) NUMBER` after its name, when the line names both. */
const printing = (entry: Entry) =>
  entry.set_code && entry.collector_number
    ? ` (${entry.set_code}) ${entry.collector_number}`
    : '';

/**
 * A list's entries grouped under the sections a client knows, each line's
 * copies added together, in the order of the sections given. A section the
 * client has no place for is left out.
 */
function grouped(
  list: ListText,
  place: (section: string) => string | undefined,
  order: readonly string[],
  line: (entry: Entry) => string,
) {
  const groups = new Map<string, Map<string, number>>(
    order.map(section => [section, new Map()]),
  );
  for (const entry of list.entries) {
    const section = place(topOf(entry.section));
    const group = section === undefined ? undefined : groups.get(section);
    if (group) {
      const written = line(entry);
      group.set(written, (group.get(written) ?? 0) + entry.count);
    }
  }
  return [...groups].filter(([, lines]) => lines.size);
}

/**
 * Magic: The Gathering Arena's text: a header for each section, then a line
 * for each card with its printing where the list names one.
 */
function arena(list: ListText): string {
  const headers: Record<string, string> = {
    commander: 'Commander',
    companion: 'Companion',
    main: 'Deck',
    sideboard: 'Sideboard',
  };
  return grouped(
    list,
    section => (section in headers ? section : undefined),
    Object.keys(headers),
    entry => `${entry.name}${printing(entry)}`,
  )
    .map(
      ([section, lines]) =>
        `${headers[section]}\n${[...lines].map(([name, count]) => `${count} ${name}`).join('\n')}`,
    )
    .join('\n\n');
}

/**
 * Magic Online's text: the main deck, a blank line, and the sideboard, which
 * also holds a commander and a companion, as Magic Online keeps them.
 */
function mtgo(list: ListText): string {
  const sideboard = new Set(['sideboard', 'commander', 'companion']);
  return grouped(
    list,
    section =>
      section === 'main'
        ? 'main'
        : sideboard.has(section)
          ? 'sideboard'
          : undefined,
    ['main', 'sideboard'],
    entry => entry.name,
  )
    .map(([, lines]) =>
      [...lines].map(([name, count]) => `${count} ${name}`).join('\n'),
    )
    .join('\n\n');
}

/**
 * The Flesh and Blood text FaBDB writes and Fabrary reads: the hero, weapons,
 * and equipment on keyed lines, then every other card with its count in
 * parentheses and its pitch colour.
 */
function fabdb(list: ListText): string {
  const keyed: Record<string, string> = {
    hero: 'Hero',
    weapons: 'Weapons',
    equipment: 'Equipment',
  };
  const named = (entry: Entry) =>
    entry.qualifier ? `${entry.name} (${entry.qualifier})` : entry.name;
  const groups = grouped(
    list,
    section => section,
    [...Object.keys(keyed), 'main', 'sideboard', 'inventory'],
    named,
  );
  const heads = groups
    .filter(([section]) => section in keyed)
    .map(
      ([section, lines]) =>
        `${keyed[section]}: ${[...lines].flatMap(([name, count]) => Array<string>(count).fill(name)).join(', ')}`,
    );
  // The core reads a Flesh and Blood list's sideboard as its inventory, and
  // FaBDB and Fabrary write the inventory under a `Sideboard:` header.
  const headers: Record<string, string> = {inventory: 'Sideboard'};
  const rest = groups
    .filter(([section]) => !(section in keyed))
    .map(([section, lines]) => {
      const cards = [...lines].map(([name, count]) => `(${count}) ${name}`);
      const header = `${headers[section] ?? section}:`;
      return (section === 'main' ? cards : [header, ...cards]).join('\n');
    });
  return [heads.join('\n'), ...rest].filter(Boolean).join('\n\n');
}

/** The programs a list is written out for, by the words that name each. */
export const clients: Record<string, Client> = {
  arena: {
    words: 'lists.export.arena',
    games: ['mtg'],
    file: 'arena.txt',
    write: arena,
  },
  mtgo: {
    words: 'lists.export.mtgo',
    games: ['mtg'],
    file: 'mtgo.txt',
    write: mtgo,
  },
  fabdb: {
    words: 'lists.export.fabdb',
    games: ['fab'],
    file: 'fabdb.txt',
    write: fabdb,
  },
};

/**
 * The main deck and sideboard as a registration sheet lists them: each card
 * once, by name. A commander is part of the deck, and a companion starts the
 * game in the sideboard.
 */
export function registered(list: ListText) {
  const counted = (...sections: string[]) =>
    [
      ...list.entries
        .filter(entry => sections.includes(topOf(entry.section)))
        .reduce(
          (names, entry) =>
            names.set(entry.name, (names.get(entry.name) ?? 0) + entry.count),
          new Map<string, number>(),
        ),
    ]
      .map(([name, count]) => ({name, count}))
      .sort((a, b) => a.name.localeCompare(b.name));
  return {
    main: counted('main', 'commander'),
    sideboard: counted('sideboard', 'companion'),
  };
}

/** The words a registration sheet is printed with, in the reader's language. */
export interface SheetWords {
  title: string;
  fields: string[];
  main: string;
  sideboard: string;
  mainTotal: string;
  sideboardTotal: string;
}

/**
 * A Magic registration sheet: the blanks a player fills in by hand, then the
 * main deck and the sideboard, each card once with its count, in two columns
 * that run on to more pages when a list is long.
 */
export function registrationSheet(list: ListText, words: SheetWords): Sheet[] {
  const {main, sideboard} = registered(list);
  const total = (lines: Array<{count: number}>) =>
    lines.reduce((sum, line) => sum + line.count, 0);
  const rows: Array<{text: string; count?: number; bold?: boolean}> = [
    {text: words.main, bold: true},
    ...main.map(line => ({text: line.name, count: line.count})),
    {text: ''},
    {text: words.sideboard, bold: true},
    ...sideboard.map(line => ({text: line.name, count: line.count})),
    {text: ''},
    {text: `${words.mainTotal} ${total(main)}`, bold: true},
    {text: `${words.sideboardTotal} ${total(sideboard)}`, bold: true},
  ];
  const margin = 48;
  const step = 14;
  const column = (letter.width - margin * 2) / 2;
  const fields = words.fields.map((label, at) => ({
    label,
    x: margin + (at % 2) * column,
    y: letter.height - 96 - Math.floor(at / 2) * 28,
  }));
  const first: Sheet = {
    words: [
      {
        x: margin,
        y: letter.height - 60,
        size: 16,
        text: words.title,
        bold: true,
      },
      ...fields.map(({label, x, y}) => ({x, y: y + 22, size: 7, text: label})),
    ],
    boxes: fields.map(({x, y}) => ({x, y, width: column - 12, height: 18})),
  };
  const sheets = [first];
  const top = (sheet: Sheet) =>
    sheet === first
      ? Math.min(...fields.map(field => field.y)) - 2 * step
      : letter.height - margin;
  let sheet = first;
  let x = margin;
  let y = top(sheet);
  for (const row of rows) {
    if (y < margin) {
      if (x === margin) {
        x += column;
      } else {
        sheet = {words: []};
        sheets.push(sheet);
        x = margin;
      }
      y = top(sheet);
    }
    if (row.count !== undefined) {
      sheet.words.push({x, y, size: 10, text: String(row.count)});
    }
    sheet.words.push({
      x: row.count === undefined ? x : x + 24,
      y,
      size: 10,
      text: row.text,
      bold: row.bold,
    });
    y -= step;
  }
  return sheets;
}

/** What a playtest slip shows of a card: words only, with no picture and no frame. */
export interface Slip {
  name: string;
  cost?: string;
  type?: string;
  text?: string;
}

/**
 * Text-only playtest slips, one for each copy, nine to a page at the size of
 * a card, each marked as a playtest card in the reader's language.
 */
export function playtestSlips(slips: Slip[], mark: string): Sheet[] {
  // A card is 63 by 88 millimetres, which is these points.
  const width = 178.58;
  const height = 249.45;
  const left = (letter.width - width * 3) / 2;
  const bottom = (letter.height - height * 3) / 2;
  const sheets: Sheet[] = [];
  slips.forEach((slip, at) => {
    if (at % 9 === 0) {
      sheets.push({words: [], boxes: []});
    }
    const sheet = sheets.at(-1)!;
    const x = left + (at % 3) * width;
    const y = bottom + (2 - Math.floor((at % 9) / 3)) * height;
    const inside = x + 8;
    let line = y + height - 18;
    const write = (text: string, size: number, most: number, bold = false) => {
      for (const part of wrap(text, most)) {
        if (line > y + 24) {
          sheet.words.push({x: inside, y: line, size, text: part, bold});
          line -= size + 2;
        }
      }
    };
    sheet.boxes!.push({x, y, width, height});
    write(slip.name, 10, 28, true);
    if (slip.cost) {
      write(slip.cost, 8, 38);
    }
    if (slip.type) {
      line -= 2;
      write(slip.type, 8, 38, true);
    }
    if (slip.text) {
      line -= 2;
      write(slip.text, 8, 38);
    }
    sheet.words.push({x: inside, y: y + 10, size: 7, text: mark, bold: true});
  });
  return sheets;
}

/** A list as the core reads it over its game's search dataset. */
export interface ReadList {
  /** The release the list was matched against. */
  release: string;
  /** The text as the core reads it, before its lines are matched. */
  parsed: ListText;
  resolved: ResolvedList;
  /** The row of each item the list names, by its id. */
  items: Record<string, Row>;
  /** How the list fares against a format, when one was given. */
  check?: Check;
}

/** A format a list is checked against: its document, and the market it is checked for. */
export interface Checked {
  document: string;
  market: string;
}

/**
 * Reads a list's text, matches its lines to the game's items, and checks it
 * against a format when one is given.
 */
async function readList(
  game: string,
  release: string,
  text: string,
  format?: Checked,
): Promise<ReadList> {
  const [core, data] = await Promise.all([
    loadCore(),
    loadSearchData(game, release),
  ]);
  const parsed = core.parse_list(game, text);
  const resolved = data.index.resolve_list(parsed);
  const items = Object.fromEntries(
    resolved.entries.flatMap(({item_id}) => {
      const row = item_id ? data.itemRows.get(item_id) : undefined;
      return row ? [[item_id!, row]] : [];
    }),
  );
  return {
    release: data.release,
    parsed,
    resolved,
    items,
    check: format
      ? core.check_list(
          resolved,
          format.document,
          Object.values(items),
          format.market,
          data.release,
        )
      : undefined,
  };
}

/** The item each of a game's lots holds copies of, by the lot's id, of those the game's dataset holds. */
async function itemsOf(
  game: string,
  release: string,
  lots: Array<Pick<Lot, 'id' | 'record'>>,
): Promise<Map<string, string>> {
  const data = await loadSearchData(game, release);
  return new Map(
    lots.flatMap(({id, record}) => {
      const product =
        record.holding.printing.game === game && lotProduct(record, data);
      const item = product && data.itemOf.get(product);
      return item ? [[id, item]] : [];
    }),
  );
}

/** Each line of a text with the printing it names, or else its item's first printing. */
async function linePrintings(
  game: string,
  release: string,
  text: string,
): Promise<Array<{entry: Entry; product_id?: string}>> {
  const [{resolved}, data] = await Promise.all([
    readList(game, release, text),
    loadSearchData(game, release),
  ]);
  return resolved.entries.map(line => ({
    entry: line.entry,
    product_id: lineProduct(line, data),
  }));
}

/** What the core's worker answers for lists and the cards they name, besides the core's own functions. */
export const listCalls = {readList, itemsOf, linePrintings};
