/** How numbers, times, and cards are put into words. */
import type {Rate} from './types.ts';
import {locale, t} from './words.ts';

const share = new Intl.NumberFormat(locale, {style: 'percent'});
const moment = new Intl.DateTimeFormat(locale, {
  dateStyle: 'medium',
  timeStyle: 'short',
});

/** A share as a whole percentage. */
export function percent(value: number): string {
  return share.format(value);
}

/** A time kept in UTC, said in the reader's own time zone. */
export function when(at: number | null | undefined): string {
  return at === null || at === undefined
    ? t('matches.time_unknown')
    : moment.format(at);
}

/** A card by its name where a catalog gave one, and by its number otherwise. */
export function cardName(
  card: number,
  names: Record<string, string | null | undefined>,
): string {
  return names[card] ?? t('card.unnamed', {card});
}

/** The words for a share of nothing. */
export interface Unknown {
  known: false;
  counted: string;
}

/** The words for a share: what was counted, the share, and its interval. */
export interface Known {
  known: true;
  counted: string;
  share: string;
  low: string;
  high: string;
  range: string;
  /** Where the share and the ends of its interval fall, from 0 to 1. */
  marks: {value: number; low: number; high: number};
}

/**
 * Puts a rate into words. A rate counted from nothing has no share, and is
 * never shown as zero.
 */
export function rateWords(rate: Rate): Known | Unknown {
  const counted = t(`record.n.${rate.unit}`, {n: rate.n});
  if (
    rate.value === null ||
    rate.interval_low === null ||
    rate.interval_high === null
  ) {
    return {known: false, counted};
  }
  const low = percent(rate.interval_low);
  const high = percent(rate.interval_high);
  return {
    known: true,
    counted,
    share: percent(rate.value),
    low,
    high,
    range: t('record.range', {low, high}),
    marks: {
      value: rate.value,
      low: rate.interval_low,
      high: rate.interval_high,
    },
  };
}

/** A rate in one cell: wins of the number counted, the share, and its interval. */
export function rateCell(rate: Rate): string {
  const words = rateWords(rate);
  return words.known
    ? t('decks.cell', {
        wins: rate.wins,
        n: rate.n,
        share: words.share,
        low: words.low,
        high: words.high,
      })
    : t('decks.cell.none');
}

/** The cards a deck has most of, by name, for telling decks apart. */
export function mostCards(
  main: {card: number; count: number}[],
  names: Record<string, string>,
  howMany = 3,
): string {
  const most = [...main].sort((a, b) => b.count - a.count || a.card - b.card);
  return most
    .slice(0, howMany)
    .map(({card, count}) => `${count} ${cardName(card, names)}`)
    .join(', ');
}
