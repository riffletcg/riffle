/**
 * The search dataset at a real game's size, for the performance tests: the
 * made-up catalog's cards, and as many more made-up Magic cards as bring it
 * to 100,000 printings, each a copy of a fixture card under a name of its
 * own, printed four times.
 */
import {cards, sets, type Card} from './catalog.ts';
import {searchFiles} from './search.ts';

/** How many printings the dataset holds, about as many as Magic's. */
export const volume = 100_000;

const printedTimes = 4;

/** The name of the made-up card a number names, which no fixture card shares. */
export const copyName = (number: number) => `Volume Card ${number}`;

/** The made-up catalog's cards, with copies of its Magic cards up to the volume. */
export function volumeCards(): Card[] {
  const all = cards();
  const magic = all.filter(card => card.game === 'mtg');
  const printings = all.reduce((sum, card) => sum + card.printings.length, 0);
  const copies = Array.from(
    {length: Math.ceil((volume - printings) / printedTimes)},
    (_v, number): Card => {
      const {row} = magic[number % magic.length];
      const id = `volume-${number}`;
      return {
        game: 'mtg',
        row: {...row, id, fields: {...row.fields, name: copyName(number)}},
        printings: Array.from({length: printedTimes}, (_w, at) => ({
          product_id: `${id}-${at}`,
          set_id: sets.mtg[at % sets.mtg.length].set_id,
          number: String(at + 1),
          extra: {},
        })),
      };
    },
  );
  return [...all, ...copies];
}

/** The search dataset's files over the cards at volume, under a release's version. */
export const volumeSearchFiles = (version: string) =>
  searchFiles(version, volumeCards());
