import {money, number, t} from '#lib/words.ts';

// A currency with an ISO 4217 code is written as the reader's language writes
// money; a game's own currency, such as play points, by its code after the amount.
const isoCode = /^[A-Z]{3}$/;

/** Writes an amount in a currency, or unknown when there is none. */
export function amount(value: number | undefined, currency: string): string {
  if (value === undefined) {
    return t('value.unknown');
  }
  return isoCode.test(currency)
    ? money(value, currency)
    : t('prices.amount', {amount: number(value), currency});
}
