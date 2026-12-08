import {page} from '$app/state';
import type {MessageKey, Values} from './i18n.ts';

/** Returns one of the site's messages in the language of the page being shown. */
export function t(key: MessageKey, values?: Values): string {
  return page.data.messages.text(key, values);
}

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
