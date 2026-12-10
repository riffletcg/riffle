import {page} from '$app/state';
import type {MessageKey, Values} from './i18n.ts';

/** Returns one of the site's messages in the language of the page being shown. */
export function t(key: MessageKey, values?: Values): string {
  return page.data.messages.text(key, values);
}

/** Writes a number in the language of the page being shown, as `Messages.number` does. */
export const number = (value: number | string) =>
  page.data.messages.number(value);

/** Writes a share from 0 to 1 as a percentage, as `Messages.percent` does. */
export const percent = (share: number) => page.data.messages.percent(share);

/** Writes an amount of money in a currency, as `Messages.money` does. */
export const money = (amount: number | string, currency: string) =>
  page.data.messages.money(amount, currency);

/** Writes a number of bytes, as `Messages.size` does. */
export const size = (bytes: number) => page.data.messages.size(bytes);

/** Joins items as a list is said, as `Messages.list` does. */
export const list = (items: readonly string[]) =>
  page.data.messages.list(items);

/** Returns the core's words for a code its result carried. */
export function coreText(
  code: string,
  params?: Record<string, unknown>,
): string {
  return page.data.messages.core(code, params);
}

/** Names a printing's rarity, such as `mythic`; a rarity without words of its own is shown as the data spells it. */
export const rarityName = (rarity: unknown) =>
  t('card.rarity.name', {rarity: shown(rarity)});

/** Names a kind of set, such as `draft_innovation`; a kind without words of its own is shown as the data spells it. */
export const setTypeName = (type: unknown) =>
  t('sets.type.name', {type: shown(type)});

/** Names a printing's finish, such as `nonfoil`, or each of a list of finishes; a finish without words of its own is shown as the data spells it. */
export function finishName(finish: unknown): string {
  return Array.isArray(finish) && finish.length
    ? finish.map(finishName).join(', ')
    : t('card.finish.name', {finish: shown(finish)});
}

/**
 * Returns a value of a game's own column as a reader sees it: in the words
 * that say the column's codes, each code of a value that joins several with
 * `+` said in turn, or else as `shown` gives it.
 */
export function ownValue(value: unknown, words?: MessageKey): string {
  return words && typeof value === 'string' && value
    ? list(value.split('+').map(code => t(words, {value: code})))
    : shown(value);
}

/** Returns a value as a reader sees it: unknown when it is missing, none when a list is empty. */
export function shown(value: unknown): string {
  if (value === null || value === undefined || value === '') {
    return t('value.unknown');
  }
  if (Array.isArray(value)) {
    return value.length ? value.join(', ') : t('value.none');
  }
  return String(value);
}
