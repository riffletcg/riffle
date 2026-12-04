import type {MessageKey} from './i18n.ts';

/** What the site shows of one game, and the notice its publisher asks for. */
export interface GameShown {
  name: MessageKey;
  /** The publisher's own words, on every page that shows the game's data. */
  notice: MessageKey;
  /** The table of the game's own columns for a card, and the columns shown. */
  cards: {table: string; columns: Record<string, MessageKey>};
  /** The table of the game's own columns for a printing, and the columns shown. */
  printings: {table: string; columns: Record<string, MessageKey>};
  /** A search the search page offers as an example. */
  example: string;
}

/** The games the site has pages for. */
export const games = {
  mtg: {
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
  },
  fab: {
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
    },
    example: 'class:guardian pitch=1',
  },
} satisfies Record<string, GameShown>;

export type Game = keyof typeof games;

/** Says whether a word names a game the site has pages for. */
export function isGame(word: string): word is Game {
  return Object.hasOwn(games, word);
}
