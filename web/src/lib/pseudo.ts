/**
 * Two made-up languages, built from the English messages, for tests.
 *
 * `en-XA` accents and lengthens every word, which shows text that would be
 * clipped in a longer language. `en-XB` runs every word right to left, which
 * shows a layout that would not mirror. Only a message's own words change:
 * its values, its plural and select branches, and its tags stay as written.
 */
import {
  parse,
  TYPE,
  type MessageFormatElement,
} from '@formatjs/icu-messageformat-parser';
import {pseudoLocales, type Catalogue, type MessageKey} from './i18n.ts';

const accents: Record<string, string> = {
  a: 'áá',
  e: 'éé',
  i: 'íí',
  o: 'óó',
  u: 'úú',
  A: 'Á',
  E: 'É',
  I: 'Í',
  O: 'Ó',
  U: 'Ú',
  c: 'ç',
  n: 'ñ',
  y: 'ý',
};

/** Accents a text and lengthens it by doubling its vowels. */
export function accent(text: string): string {
  return text.replace(/[aeiouAEIOUcny]/g, letter => accents[letter]);
}

/** Wraps a text in an override, so that it is drawn right to left. */
export function mirror(text: string): string {
  return /\S/.test(text) ? `\u202e${text}\u202c` : text;
}

function rewrite(
  elements: MessageFormatElement[],
  change: (text: string) => string,
): MessageFormatElement[] {
  return elements.map(element => {
    switch (element.type) {
      case TYPE.literal:
        return {...element, value: change(element.value)};
      case TYPE.tag:
        return {...element, children: rewrite(element.children, change)};
      case TYPE.select:
      case TYPE.plural:
        return {
          ...element,
          options: Object.fromEntries(
            Object.entries(element.options).map(([name, option]) => [
              name,
              {...option, value: rewrite(option.value, change)},
            ]),
          ),
        };
      default:
        return element;
    }
  });
}

const changes: Record<string, (text: string) => string> = {
  [pseudoLocales.accented]: accent,
  [pseudoLocales.mirrored]: mirror,
};

/** Rewrites one message's own words. */
export function pseudoMessage(
  locale: string,
  message: string,
): MessageFormatElement[] {
  return rewrite(parse(message), changes[locale]);
}

/** Builds a made-up language's messages from the English ones. */
export function pseudoCatalogue(
  locale: string,
  english: Record<MessageKey, string>,
): Catalogue {
  return Object.fromEntries(
    Object.entries(english).map(([key, message]) => [
      key,
      pseudoMessage(locale, message),
    ]),
  ) as Catalogue;
}
