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
