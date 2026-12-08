/**
 * The games the site has pages for: one entry each, which the address
 * matchers, the navigation, the sitemaps, and the game pages all read.
 *
 * A game's pages may wait for its publisher's written permission. Such a game
 * is marked `gated`, and a build leaves it out entirely, unless the build is
 * made with its code in `VITE_RIFFLE_GAMES`, as in
 * `VITE_RIFFLE_GAMES=swl pnpm build`. Left out, no address of it answers and
 * no page links to it.
 */
import type {MessageKey} from './i18n.ts';

/** A table of a game's own columns, and the words each column shown is named by. */
interface OwnColumns {
  table: string;
  columns: Record<string, MessageKey>;
  /**
   * The words that say a column's values, for a column a release fills with
   * codes, such as `alpha` or `extended_art`; a value of several codes joins
   * them with `+`. A column not named here is shown as it is.
   */
  values?: Record<string, MessageKey>;
}

/** What the site shows of a card game, and the notice its publisher asks for. */
export interface GameShown {
  kind: 'cards';
  name: MessageKey;
  /** The publisher's own words, on every page that shows the game's data. */
  notice: MessageKey;
  /** The table of the game's own columns for a card, and the columns shown. */
  cards: OwnColumns;
  /** The table of the game's own columns for a printing, and the columns shown. */
  printings: OwnColumns;
  /** A search the search page offers as an example. */
  example: string;
  /**
   * What the calculators ask about first when they are opened from the
   * game's pages: a deck's cards, the copies of one card it runs, and an
   * opening hand; and whether the game has mulligans to work out.
   */
  tools: {deck: number; copies: number; hand: number; mulligans: boolean};
  gated?: boolean;
}

/**
 * What the site shows of a game whose lists are built from units, as a
 * miniatures game's are. Its name and its publisher's notice are read from
 * the catalog release, which carries both, so the site holds no words of its
 * own about the game.
 */
export interface UnitGameShown {
  kind: 'units';
  /** The table of the game's own columns for a unit, and the columns shown. */
  units: OwnColumns;
  gated?: boolean;
}

const registry = {
  mtg: {
    kind: 'cards',
    name: 'game.mtg',
    notice: 'notice.wizards',
    cards: {
      table: 'mtg_cards',
      columns: {
        mana_cost: 'card.mtg.mana_cost',
        mana_value: 'card.mtg.mana_value',
        colors: 'card.mtg.colors',
        color_identity: 'card.mtg.color_identity',
        keywords: 'card.mtg.keywords',
      },
    },
    printings: {
      table: 'mtg_printings',
      columns: {border: 'card.mtg.border', frame: 'card.mtg.frame'},
    },
    example: 't:creature c:r mv<=2',
    tools: {deck: 60, copies: 4, hand: 7, mulligans: true},
  },
  fab: {
    kind: 'cards',
    name: 'game.fab',
    notice: 'notices.lss.body',
    cards: {
      table: 'fab_cards',
      columns: {
        pitch: 'card.fab.pitch',
        cost: 'card.fab.cost',
        power: 'card.fab.power',
        defense: 'card.fab.defense',
        life: 'card.fab.life',
        intellect: 'card.fab.intellect',
        classes: 'card.fab.classes',
        talents: 'card.fab.talents',
      },
    },
    printings: {
      table: 'fab_printings',
      columns: {
        edition: 'card.fab.edition',
        art_variation: 'card.fab.art_variation',
      },
      values: {
        edition: 'card.fab.edition.value',
        art_variation: 'card.fab.art_variation.value',
      },
    },
    example: 'class:guardian pitch=1',
    // A Classic Constructed deck, three copies of a card, and a hand of four,
    // most heroes' intellect. Flesh and Blood has no mulligan.
    tools: {deck: 60, copies: 3, hand: 4, mulligans: false},
  },
  // Its publisher has not yet answered in writing, so its pages wait (owner question 3).
  swl: {
    kind: 'units',
    gated: true,
    units: {
      table: 'swl_units',
      columns: {one_per_army: 'units.swl.one_per_army'},
    },
  },
} satisfies Record<string, GameShown | UnitGameShown>;

type Registry = typeof registry;
type OfKind<K> = {
  [C in keyof Registry]: Registry[C]['kind'] extends K ? C : never;
}[keyof Registry];

/** A card game. */
export type Game = OfKind<'cards'>;
/** A game whose lists are built from units. */
export type UnitGame = OfKind<'units'>;

// The gated games this build shows. The framework also reads this module
// under Node while it builds, where there is no `import.meta.env`.
const built = import.meta.env as ImportMetaEnv | undefined;
const opened: string[] = built?.VITE_RIFFLE_GAMES?.split(',') ?? [];

/**
 * The games of one kind this build shows. A game it leaves out is missing
 * though its type names it, so a code from outside the site is asked about
 * with `isGame` or `isUnitGame` before it is used.
 */
function shownOf<K extends 'cards' | 'units'>(kind: K) {
  return Object.fromEntries(
    Object.entries(registry).filter(
      ([code, game]) =>
        game.kind === kind &&
        (!('gated' in game) || !game.gated || opened.includes(code)),
    ),
  ) as {[C in OfKind<K>]: Registry[C]};
}

/** The card games the site has pages for. */
export const games = shownOf('cards');

/** The games built from units that the site has pages for. */
export const unitGames = shownOf('units');

/** Says whether a word names a card game the site has pages for. */
export function isGame(word: string): word is Game {
  return Object.hasOwn(games, word);
}

/** Says whether a word names a game built from units that the site has pages for. */
export function isUnitGame(word: string): word is UnitGame {
  return Object.hasOwn(unitGames, word);
}

/** Every game the site has pages for, the card games first. */
export const shownGames = [
  ...Object.keys(games),
  ...Object.keys(unitGames),
] as Array<Game | UnitGame>;

/** Says whether a word names a game of either kind the site has pages for. */
export const isShown = (word: string): word is Game | UnitGame =>
  isGame(word) || isUnitGame(word);
