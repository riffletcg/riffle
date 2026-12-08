/**
 * What a deck's lines add up to, the same on a published deck's page and in
 * the list editor: each card's type group, the count of lands, the mean mana
 * value, and the curve.
 */
import type {Game} from '#lib/games.ts';
import type {MessageKey} from '#lib/i18n.ts';

/**
 * The groups a game's cards are shown in, in the order a deck is read. A card
 * goes in the first group of `precedence` its type line names, so an artifact
 * creature is a creature and an enchantment land a land.
 */
const types: Record<Game, {shown: string[]; precedence: string[]}> = {
  mtg: {
    shown: [
      'creature',
      'planeswalker',
      'battle',
      'instant',
      'sorcery',
      'artifact',
      'enchantment',
      'land',
    ],
    precedence: [
      'creature',
      'planeswalker',
      'battle',
      'land',
      'instant',
      'sorcery',
      'artifact',
      'enchantment',
    ],
  },
  fab: {
    shown: [
      'hero',
      'weapon',
      'equipment',
      'action',
      'attack_reaction',
      'defense_reaction',
      'instant',
    ],
    precedence: [
      'hero',
      'weapon',
      'equipment',
      'attack_reaction',
      'defense_reaction',
      'instant',
      'action',
    ],
  },
};

/** The group of cards a type line names nothing of. */
export const otherType = 'other';

/** The section of a list whose cards are counted and grouped by type, and the one that stands apart. */
export const mainSection = 'main';
export const sideboardSection = 'sideboard';

/** The field a game's curve counts, and its words. */
export const measures: Record<
  Game,
  {field: string; label: MessageKey; average: MessageKey}
> = {
  mtg: {
    field: 'mana_value',
    label: 'card.mtg.mana_value',
    average: 'deck.average.mtg',
  },
  fab: {field: 'cost', label: 'card.fab.cost', average: 'deck.average.fab'},
};

/** The curve's last column counts this value and every higher one. */
const highest = 7;

/** The type group a card's type line puts it in. */
export function typeOf(game: Game, line: string | undefined): string {
  const words = (line ?? '').toLowerCase().replaceAll(/\s+/g, '_');
  return (
    types[game].precedence.find(type =>
      new RegExp(`(^|_)${type}(_|$)`).test(words),
    ) ?? otherType
  );
}

/** Orders type groups as a deck is read, with cards of no group last. */
export function byType(game: Game) {
  const at = (type: string) => {
    const index = types[game].shown.indexOf(type);
    return index < 0 ? types[game].shown.length : index;
  };
  return (a: string, b: string) => at(a) - at(b);
}

/** One line of a deck as it is counted: how many, its type group, and its value on the game's curve. */
export interface Counted {
  count: number;
  type: string;
  value?: number;
}

/**
 * Adds a deck's lines up: its cards, its lands, the mean value of the cards
 * that are not lands, and how many of those cards have each value, with every
 * value from the lowest to the highest present.
 */
export function summarize(lines: Counted[]) {
  const spells = lines.filter(line => line.type !== 'land');
  const valued = spells.filter(line => line.value !== undefined);
  const weight = valued.reduce((sum, line) => sum + line.count, 0);
  const columns = new Map<number, number>();
  for (const {count, value} of valued) {
    const column = Math.min(value!, highest);
    columns.set(column, (columns.get(column) ?? 0) + count);
  }
  const values = [...columns.keys()];
  const low = Math.min(...values);
  const curve = values.length
    ? Array.from({length: Math.max(...values) - low + 1}, (_v, at) => ({
        value: low + at,
        label: low + at === highest ? `${highest}+` : String(low + at),
        count: columns.get(low + at) ?? 0,
      }))
    : [];
  return {
    cards: lines.reduce((sum, line) => sum + line.count, 0),
    lands: lines.reduce(
      (sum, line) => sum + (line.type === 'land' ? line.count : 0),
      0,
    ),
    average: weight
      ? Math.round(
          (valued.reduce((sum, line) => sum + line.value! * line.count, 0) /
            weight) *
            100,
        ) / 100
      : undefined,
    curve,
  };
}
