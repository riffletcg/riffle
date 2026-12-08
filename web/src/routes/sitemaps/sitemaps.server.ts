/**
 * The sitemaps: one for each game and kind of page built from a release,
 * split in parts the sitemap protocol allows, and an index naming them all.
 *
 * Each kind's addresses are read from its table in the served release, the
 * Parquet file every release holds whatever its size, two columns at a time
 * and in parts of the file, so a table of millions of rows is never read
 * whole. Only pages anyone may read are listed: the pages of a release.
 */
import {isGame, isUnitGame, type Game, type UnitGame} from '#lib/games.ts';
import {readColumns, type Release} from '#lib/server/release.ts';
import {site} from '#lib/site.ts';

/** Where one kind of page is read from, and where it is. */
interface Listed {
  dataset: string;
  table: string;
  /** The column naming the page. */
  id: string;
  /** The folder of a game's pages the page is under. */
  folder: string;
  /** A column that, holding a value, says the row has no page of its own. */
  unless?: string;
  /** Says whether a game has pages of this kind. */
  has: (game: string) => game is Game | UnitGame;
}

/** The kinds of page a sitemap lists. */
export const kinds = {
  // An item folded into another is read at the other's page.
  cards: {
    dataset: 'catalog',
    table: 'items',
    id: 'item_id',
    folder: 'card',
    unless: 'merged_into',
    has: isGame,
  },
  sets: {
    dataset: 'catalog',
    table: 'sets',
    id: 'set_id',
    folder: 'set',
    has: isGame,
  },
  events: {
    dataset: 'metagame',
    table: 'events',
    id: 'event_id',
    folder: 'event',
    has: isGame,
  },
  decks: {
    dataset: 'metagame',
    table: 'lists',
    id: 'list_id',
    folder: 'deck',
    has: isGame,
  },
  units: {
    dataset: 'catalog',
    table: 'units',
    id: 'item_id',
    folder: 'unit',
    has: isUnitGame,
  },
} satisfies Record<string, Listed>;

export type Kind = keyof typeof kinds;

export const isKind = (kind: string): kind is Kind =>
  Object.hasOwn(kinds, kind);

/** The most addresses a sitemap may name, and its largest size before compression. */
export const limits = {addresses: 50_000, bytes: 50 * 1024 * 1024};

// The protocol takes addresses shorter than this.
const longest = 2048;

const namespace = 'http://www.sitemaps.org/schemas/sitemap/0.9';
const declaration = '<?xml version="1.0" encoding="UTF-8"?>\n';

const escaped = (text: string) =>
  text.replace(/[&<>"']/g, character => `&#${character.codePointAt(0)};`);

/**
 * The address of every page of one kind, by game, and the release they were
 * read from. An address the protocol could not name is left out.
 */
export async function pagesOf(
  kind: Kind,
): Promise<{pages: Map<Game | UnitGame, string[]>; release?: Release}> {
  const {dataset, table, id, folder, unless, has}: Listed = kinds[kind];
  const read = await readColumns(dataset, table, [
    id,
    'game_id',
    ...(unless ? [unless] : []),
  ]);
  const pages = new Map<Game | UnitGame, string[]>();
  for (const row of read?.rows ?? []) {
    const game = String(row.game_id);
    const address = `${site.origin}/${game}/${folder}/${encodeURIComponent(String(row[id]))}`;
    if (has(game) && !(unless && row[unless]) && address.length < longest) {
      if (!pages.has(game)) {
        pages.set(game, []);
      }
      pages.get(game)!.push(address);
    }
  }
  return {pages, release: read?.release};
}

/**
 * Splits addresses into the sitemaps that name them, in order, each within
 * the protocol's limits on addresses and size. An address is written in
 * ASCII alone, so its length is its size in bytes.
 */
export function split(addresses: string[]): string[][] {
  const room = limits.bytes - urlset([]).length;
  const sitemaps: string[][] = [];
  let size = 0;
  for (const address of addresses) {
    const length = entry('url', address).length;
    const last = sitemaps.at(-1);
    if (last && last.length < limits.addresses && size + length <= room) {
      last.push(address);
      size += length;
    } else {
      sitemaps.push([address]);
      size = length;
    }
  }
  return sitemaps;
}

/** Writes one entry of a sitemap or of an index, naming one address. */
const entry = (tag: 'url' | 'sitemap', address: string) =>
  `<${tag}><loc>${escaped(address)}</loc></${tag}>\n`;

/** Writes a sitemap naming pages. */
export const urlset = (addresses: string[]) =>
  `${declaration}<urlset xmlns="${namespace}">\n${addresses
    .map(address => entry('url', address))
    .join('')}</urlset>\n`;

/** Writes a sitemap index naming sitemaps. */
export const sitemapIndex = (sitemaps: string[]) =>
  `${declaration}<sitemapindex xmlns="${namespace}">\n${sitemaps
    .map(address => entry('sitemap', address))
    .join('')}</sitemapindex>\n`;

/** The address of one part of the sitemap of a game's pages of one kind, counted from 1. */
export const sitemapAddress = (
  game: Game | UnitGame,
  kind: Kind,
  part: number,
) => `${site.origin}/sitemaps/${game}/${kind}/${part}.xml`;

/** Answers with a sitemap or a sitemap index. */
export const xml = (body: string) =>
  new Response(body, {
    headers: {'Content-Type': 'application/xml; charset=utf-8'},
  });
