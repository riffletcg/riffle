/** A printing a lot holds, as a reader names it: its card, set, and number, its edition, art variation, and pitch where its game prints them, and a Magic printing's frame, border, and promo where they are not the usual. */
import type {Printing} from '#lib/collection.ts';
import {games, isGame, type GameShown} from '#lib/games.ts';
import {ownValue, t} from '#lib/words.ts';

// The frame and border most Magic printings have, which a label leaves out.
const usual = {frame: '2015', border: 'black'};

/**
 * A printing's set and number, with its edition and art variation where they
 * tell it apart, in the words its game says them in, leaving out a normal art
 * and a set printed in one edition; its pitch, where it has one; and a frame
 * or border that is not the usual one, and whether it is a promo, where the
 * core says.
 */
export function printingCode(printing: Printing): string {
  const words = isGame(printing.game)
    ? ((games[printing.game] as GameShown).printings.values ?? {})
    : {};
  const worded = (field: 'edition' | 'art_variation') => {
    const value = printing[field];
    return value && value !== 'none' && words[field]
      ? ownValue(value, words[field])
      : 'none';
  };
  const unusual = (field: keyof typeof usual) => {
    const value = printing[field];
    return value && value !== usual[field] ? value : 'none';
  };
  return t('collection.code', {
    code: [printing.set_code, printing.collector_number]
      .filter(Boolean)
      .join(' '),
    edition: worded('edition'),
    art: worded('art_variation'),
    pitch: printing.pitch ? String(printing.pitch) : 'none',
    frame: unusual('frame'),
    border: unusual('border'),
    promo: String(printing.promo === true),
  });
}

/** A printing as a reader names it: its card's name, then its set and number. */
export const printingName = (printing: Printing) =>
  t('collection.printing', {name: printing.name, code: printingCode(printing)});
