import type {Game} from '#lib/games.ts';
import type {MessageKey} from '#lib/i18n.ts';

/** A search the page offers as a way in, and the words that say what it asks about. */
export interface Tip {
  q: string;
  label: MessageKey;
}

/** The searches each game's page offers, one for each kind of question. */
export const tips: Record<Game, Tip[]> = {
  mtg: [
    {q: 't:artifact', label: 'card.type'},
    {q: 'c:r', label: 'card.mtg.colors'},
    {q: 'mv<=2', label: 'card.mtg.mana_value'},
    {q: 'o:draw', label: 'search.tip.text'},
    {q: 'f:commander', label: 'search.tip.format'},
    {q: 'usd<1', label: 'search.tip.price'},
    {q: 's:m3c', label: 'card.set'},
  ],
  fab: [
    {q: 'class:guardian', label: 'card.fab.classes'},
    {q: 'pitch=1', label: 'card.fab.pitch'},
    {q: 't:action', label: 'card.type'},
    {q: 'pow>=6', label: 'card.fab.power'},
    {q: 'def=3', label: 'card.fab.defense'},
    {q: 'o:"go again"', label: 'search.tip.text'},
    {q: 's:wtr', label: 'card.set'},
  ],
};

/** A rule of the search language, and an example of it in each game. */
export type Rule = 'and' | 'or' | 'group' | 'not' | 'quoted' | 'word' | 'exact';

/** An example of each rule of the search language, for the page that explains it. */
export const rules: Record<Game, Record<Rule, string>> = {
  mtg: {
    and: 't:creature c:r mv<=2',
    or: 't:artifact or t:land c:c',
    group: '(t:artifact or t:instant) mv<=1',
    not: '-c:r -(t:creature or t:land)',
    quoted: 'o:"any target"',
    word: 'bolt',
    exact: '!"sol ring"',
  },
  fab: {
    and: 'class:guardian pitch=1',
    or: 'class:ninja or class:warrior',
    group: '(t:attack or t:instant) pitch=3',
    not: '-pitch=1 -(class:guardian or class:brute)',
    quoted: 'o:"go again"',
    word: 'snatch',
    exact: '!"command and conquer"',
  },
};
