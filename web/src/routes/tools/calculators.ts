/**
 * The calculators: what each one asks, read from its page's address, and
 * what it answers, worked out by the shared core's exact math.
 *
 * The same code answers on the server, for a reader without scripts, and in
 * the page, with the core in its worker, so both give the same answer. Every
 * chance comes from the core; this module only reads what was asked, hands it
 * to the core, and gathers what the core gives back.
 */
import type {
  Castability,
  Chance,
  Distribution,
  Look,
  Mulligans,
  Odds,
  Problem,
  Source,
} from 'riffle-core';
import type {Core} from '#lib/core.ts';
import {games, isGame, type Game} from '#lib/games.ts';

/** The core's functions the calculators call. */
type MathCall =
  | 'cards_seen'
  | 'draw'
  | 'draw_table'
  | 'draw_groups'
  | 'mulligans'
  | 'mana_cost'
  | 'castable';

/** Asks the core one of its math functions, wherever the core runs. */
export type Ask = <K extends MathCall>(
  name: K,
  ...args: Parameters<Core[K]>
) => Promise<ReturnType<Core[K]>>;

/** Asks a core loaded where this script runs, such as the server's. */
export const askLoaded =
  (core: Core): Ask =>
  async (name, ...args) =>
    (core[name] as (...args: unknown[]) => never)(...args);

/** A form's fields as an address holds them: each value as text. */
export type Form = Record<string, string>;

/** One calculator: how it reads what was asked, writes it back, and answers it. */
export interface Calculator<I, A> {
  read(query: URLSearchParams): I;
  write(inputs: I): Form;
  work(ask: Ask, inputs: I): Promise<A>;
}

// The largest whole number the core's functions take.
const largest = 2 ** 32 - 1;

/** The turns every chart by turn shows, from the first. */
export const chartTurns = 10;

/** The most groups, sources, and hands a calculator takes, so its form has a row for each. */
export const most = {groups: 3, sources: 5, looks: 7};

/**
 * Reads a whole number from an address: `fallback` when the address does not
 * name it, nothing when it names it with nothing or with what is not a whole
 * number, and the most the core takes when it is larger.
 */
function optional(
  query: URLSearchParams,
  name: string,
  fallback?: number,
): number | undefined {
  const text = query.get(name)?.trim();
  if (text === undefined) {
    return fallback;
  }
  const value = Number(text);
  return text && Number.isInteger(value) && value >= 0
    ? Math.min(value, largest)
    : undefined;
}

/** Reads a whole number from an address, as `optional` does, with `blank` where it names none. */
const whole = (
  query: URLSearchParams,
  name: string,
  fallback: number,
  blank = fallback,
) => optional(query, name, fallback) ?? blank;

/** Reads one of a few words from an address, or the first of them. */
function oneOf<T extends string>(
  query: URLSearchParams,
  name: string,
  words: readonly T[],
): T {
  return words.find(word => word === query.get(name)) ?? words[0];
}

const text = (value: number | undefined) =>
  value === undefined ? '' : String(value);

/** Who takes the first turn, which skips that turn's draw. */
export const orders = ['play', 'draw'] as const;

/**
 * The game the tools were opened from, as `?game=` names it, whose decks and
 * hands they ask about first; Magic's when none is named.
 */
export function gameOf(query: Pick<URLSearchParams, 'get'>): Game {
  const named = query.get('game') ?? '';
  return isGame(named) ? named : 'mtg';
}

/** A deck, its opening hand, and the turn the cards seen are counted by, in a game. */
interface Seen {
  game: Game;
  deck: number;
  hand: number;
  turn: number;
  order: (typeof orders)[number];
}

function readSeen(query: URLSearchParams, turn: number): Seen {
  const game = gameOf(query);
  const {deck, hand} = games[game].tools;
  return {
    game,
    deck: whole(query, 'deck', deck),
    hand: whole(query, 'hand', hand),
    // The first turn is the first a player has seen cards by.
    turn: Math.max(1, whole(query, 'turn', turn)),
    order: oneOf(query, 'order', orders),
  };
}

function writeSeen({game, deck, hand, turn, order}: Seen): Form {
  return {game, deck: text(deck), hand: text(hand), turn: text(turn), order};
}

/** The cards seen by a turn, as the core counts them; no more than the deck holds. */
async function seenBy(ask: Ask, {deck, hand, order}: Seen, turn: number) {
  const {cards} = await ask('cards_seen', hand, turn, order === 'play');
  return Math.min(cards, deck);
}

/** The turns a chart by turn shows. */
const turns = () => Array.from({length: chartTurns}, (_v, at) => at + 1);

/** Every problem the core found in its answers, each once. */
export function problemsOf(
  ...answers: Array<{problems?: Problem[]}>
): Problem[] {
  const found = new Map<string, Problem>();
  for (const problem of answers.flatMap(answer => answer.problems ?? [])) {
    found.set(`${problem.code} ${problem.path}`, problem);
  }
  return [...found.values()];
}

export interface DrawAsked extends Seen {
  copies: number;
  wanted: number;
}

export interface DrawAnswer {
  asked: DrawAsked;
  seen: number;
  /** The chance of exactly, at least, and at most the copies wanted. */
  odds: Odds;
  /** The chance of each number of copies, from none upward. */
  table: Distribution;
  problems: Problem[];
}

/** The chance of drawing copies of a card by a turn. */
export const draw: Calculator<DrawAsked, DrawAnswer> = {
  read: query => ({
    ...readSeen(query, 3),
    copies: whole(query, 'copies', games[gameOf(query)].tools.copies),
    wanted: whole(query, 'wanted', 1),
  }),
  write: asked => ({
    ...writeSeen(asked),
    copies: text(asked.copies),
    wanted: text(asked.wanted),
  }),
  async work(ask, asked) {
    const seen = await seenBy(ask, asked, asked.turn);
    const [odds, table] = await Promise.all([
      ask('draw', asked.deck, asked.copies, seen, asked.wanted),
      ask('draw_table', asked.deck, asked.copies, seen),
    ]);
    return {asked, seen, odds, table, problems: problemsOf(odds, table)};
  },
};

/** A part of a deck, and how many of it a hand must hold. */
export interface Group {
  size: number;
  least: number;
  most?: number;
}

export interface HandAsked extends Seen {
  groups: Group[];
}

/** A chance at one turn. */
export interface ByTurn<T> {
  turn: number;
  seen: number;
  chance: T;
}

export interface HandAnswer {
  asked: HandAsked;
  /** The chance at the turn asked. */
  at: ByTurn<Chance>;
  /** The chance at each turn a chart shows. */
  turns: Array<ByTurn<Chance>>;
  problems: Problem[];
}

// The groups an opening hand is asked about first: lands, and a card of
// which the game's usual copies are run.
const handGroups = (copies: number): Group[] => [
  {size: 24, least: 2, most: 4},
  {size: copies, least: 1},
  {size: 0, least: 0},
];

/** Works out one answer at each turn a chart shows and at the turn asked. */
async function byTurn<T extends {problems?: Problem[]}>(
  ask: Ask,
  seen: Seen,
  chance: (seen: number) => Promise<T>,
) {
  const at = async (turn: number): Promise<ByTurn<T>> => {
    const cards = await seenBy(ask, seen, turn);
    return {turn, seen: cards, chance: await chance(cards)};
  };
  const shown = await Promise.all(turns().map(at));
  const asked = shown[seen.turn - 1] ?? (await at(seen.turn));
  return {
    at: asked,
    turns: shown,
    problems: problemsOf(...[asked, ...shown].map(each => each.chance)),
  };
}

/** The chance an opening hand, or the cards seen by a turn, hold enough of each group. */
export const hand: Calculator<HandAsked, HandAnswer> = {
  read(query) {
    const groups = handGroups(games[gameOf(query)].tools.copies).map(
      (given, at) => {
        const row = at + 1;
        return {
          size: whole(query, `size${row}`, given.size, 0),
          least: whole(query, `least${row}`, given.least, 0),
          most: optional(query, `most${row}`, given.most),
        };
      },
    );
    return {...readSeen(query, 1), groups};
  },
  write: asked => ({
    ...writeSeen(asked),
    ...Object.fromEntries(
      asked.groups.flatMap((group, at) => [
        [`size${at + 1}`, text(group.size)],
        [`least${at + 1}`, text(group.least)],
        [`most${at + 1}`, text(group.most)],
      ]),
    ),
  }),
  async work(ask, asked) {
    // A group of no cards asks nothing of a hand.
    const groups = asked.groups
      .filter(group => group.size > 0)
      .map(({size, least, most}) => ({size, at_least: least, at_most: most}));
    const answer = await byTurn(ask, asked, seen =>
      ask('draw_groups', asked.deck, groups, seen),
    );
    return {asked, ...answer};
  },
};

/** Whether each new hand has as many cards as the first, or one fewer than the hand before. */
export const mulliganRules = ['same', 'fewer'] as const;

export interface MulligansAsked {
  deck: number;
  hand: number;
  wanted: number;
  least: number;
  most: number;
  looks: number;
  rule: (typeof mulliganRules)[number];
}

export interface MulligansAnswer {
  asked: MulligansAsked;
  /** The hands looked at, in order. */
  looks: Look[];
  table: Mulligans;
  problems: Problem[];
}

/** The chance of keeping a hand at each look, under a mulligan rule. */
export const mulligans: Calculator<MulligansAsked, MulligansAnswer> = {
  read: query => ({
    deck: whole(query, 'deck', 60),
    hand: whole(query, 'hand', 7),
    wanted: whole(query, 'wanted', 24),
    least: whole(query, 'least', 2),
    most: whole(query, 'most', 5),
    looks: Math.max(1, Math.min(whole(query, 'looks', 3), most.looks)),
    rule: oneOf(query, 'rule', mulliganRules),
  }),
  write: asked =>
    Object.fromEntries(
      Object.entries(asked).map(([name, value]) => [name, String(value)]),
    ),
  async work(ask, asked) {
    const cards = (look: number) =>
      asked.rule === 'same' ? asked.hand : asked.hand - look;
    const looks = Array.from({length: asked.looks}, (_v, look) => ({
      cards: cards(look),
      keep_at_least: asked.least,
      keep_at_most: asked.most,
    })).filter(look => look.cards > 0);
    const table = await ask('mulligans', asked.deck, asked.wanted, looks);
    return {asked, looks, table, problems: problemsOf(table)};
  },
};

/** A row of sources: the letters of the kinds each makes, and how many the deck runs. */
export interface Sources {
  makes: string;
  count: number;
}

export interface ManaAsked extends Seen {
  cost: string;
  sources: Sources[];
}

/** The chances by turn, or nothing when the cost could not be read. */
export type ManaAnswer = {asked: ManaAsked; problems: Problem[]} & (
  | {at: ByTurn<Castability>; turns: Array<ByTurn<Castability>>}
  | {at?: undefined; turns?: undefined}
);

// The deck a mana base is asked about first: fourteen red sources and ten green, for a cost of one and two red.
const manaSources: Sources[] = [
  {makes: 'R', count: 14},
  {makes: 'G', count: 10},
  ...Array.from({length: most.sources - 2}, () => ({makes: '', count: 0})),
];

// A kind is named by one letter.
const letters = (written: string) =>
  [...written.toUpperCase()].filter(each => /\p{L}/u.test(each));

/** The chance the sources seen by a turn can pay a cost: the mana base calculator. */
export const mana: Calculator<ManaAsked, ManaAnswer> = {
  read(query) {
    const sources = manaSources.map((given, at) => ({
      makes: (query.get(`makes${at + 1}`) ?? given.makes).trim(),
      count: whole(query, `count${at + 1}`, given.count, 0),
    }));
    const cost = (query.get('cost') ?? '1RR').trim();
    return {...readSeen(query, 3), cost, sources};
  },
  write: asked => ({
    ...writeSeen(asked),
    cost: asked.cost,
    ...Object.fromEntries(
      asked.sources.flatMap((row, at) => [
        [`makes${at + 1}`, row.makes],
        [`count${at + 1}`, text(row.count)],
      ]),
    ),
  }),
  async work(ask, asked) {
    // The core reads the cost as the card writes it; an X counts as nothing.
    const {cost, problems} = await ask('mana_cost', asked.cost);
    if (!cost) {
      return {asked, problems: problems ?? []};
    }
    const sources: Source[] = asked.sources
      .filter(row => row.count > 0)
      .map(row => ({
        makes: [...new Set(letters(row.makes))],
        count: row.count,
      }));
    const answer = await byTurn(ask, asked, seen =>
      ask('castable', asked.deck, sources, cost, seen),
    );
    return {asked, ...answer};
  },
};

/** Every calculator, by the name its page and its words go by. */
export const calculators = {draw, hand, mulligans, mana};

export type CalculatorName = keyof typeof calculators;
