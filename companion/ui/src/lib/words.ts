/**
 * The companion's own words, one file per language under `messages/`.
 *
 * A message is written in ICU MessageFormat, as the website's are.
 */
import {IntlMessageFormat} from 'intl-messageformat';
import english from '../../messages/en.json';

export type MessageKey = keyof typeof english;
export type Values = Record<string, string | number>;

export const locale = 'en';

const compiled = new Map<MessageKey, IntlMessageFormat>();

/** Returns one of the companion's messages with its values filled in. */
export function t(key: MessageKey, values?: Values): string {
  let message = compiled.get(key);
  if (!message) {
    message = new IntlMessageFormat(english[key], locale);
    compiled.set(key, message);
  }
  return String(message.format(values));
}
