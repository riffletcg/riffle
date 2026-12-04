/**
 * The site's own words, one file per language under `messages/`.
 *
 * A message is written in ICU MessageFormat. A language is added by adding
 * its file; each file becomes its own chunk, so a reader downloads one.
 */
import type {MessageFormatElement} from '@formatjs/icu-messageformat-parser';
import {IntlMessageFormat} from 'intl-messageformat';
import type english from '../../messages/en.json';

export type MessageKey = keyof typeof english;
/** A message as written, or as the parser read it. */
export type Message = string | MessageFormatElement[];
export type Catalogue = Record<MessageKey, Message>;
export type Values = Record<string, string | number | Date>;
/** A run of plain text, or a run that one of the message's tags wraps. */
export type Part = string | {tag: string; text: string};

/** The language the messages are written in, and the one every other falls back to. */
export const sourceLocale = 'en';

/** Two made-up languages for tests: one long and accented, one right to left. */
export const pseudoLocales = {accented: 'en-XA', mirrored: 'en-XB'} as const;
const pseudoTags: readonly string[] = Object.values(pseudoLocales);

const files = import.meta.glob<Record<MessageKey, string>>(
  '../../messages/*.json',
  {import: 'default'},
);
const loaders = new Map(
  Object.entries(files).map(([path, load]) => [
    path.slice(path.lastIndexOf('/') + 1, -'.json'.length),
    load,
  ]),
);

/** The languages the site has words for. */
export const locales = [...loaders.keys()];

// The core's words for the codes its results carry, one file per language.
const coreFiles = import.meta.glob<Record<string, string>>(
  '../../../core/messages/*.json',
  {import: 'default'},
);
const coreLoaders = new Map(
  Object.entries(coreFiles).map(([path, load]) => [
    path.slice(path.lastIndexOf('/') + 1, -'.json'.length),
    load,
  ]),
);

/** Words for the core's codes, by code. */
export type CoreCatalogue = Record<string, Message>;

/** Loads the core's words in one language, or in English where it has none. */
export async function loadCoreCatalogue(
  locale: string,
): Promise<CoreCatalogue> {
  const english = await coreLoaders.get(sourceLocale)!();
  if (pseudoTags.includes(locale)) {
    const {pseudoCatalogue} = await import('./pseudo.ts');
    return pseudoCatalogue(locale, english as Record<MessageKey, string>);
  }
  return (await coreLoaders.get(locale)?.()) ?? english;
}

/** Loads one language's messages. */
export async function loadCatalogue(locale: string): Promise<Catalogue> {
  if (pseudoTags.includes(locale)) {
    const {pseudoCatalogue} = await import('./pseudo.ts');
    return pseudoCatalogue(locale, await loaders.get(sourceLocale)!());
  }
  return loaders.get(locale)!();
}

const rightToLeftScripts = new Set([
  'Adlm',
  'Arab',
  'Hebr',
  'Nkoo',
  'Syrc',
  'Thaa',
]);

/** Returns the direction a language is written in. */
export function direction(locale: string): 'ltr' | 'rtl' {
  const script = new Intl.Locale(locale).maximize().script ?? '';
  return locale === pseudoLocales.mirrored || rightToLeftScripts.has(script)
    ? 'rtl'
    : 'ltr';
}

/**
 * Picks the language to answer in from a request's `Accept-Language`.
 *
 * Each language the reader lists is tried in their order of preference,
 * first as written and then with its subtags dropped from the end.
 */
export function resolveLocale(
  acceptLanguage: string | null,
  available: readonly string[],
): string {
  const byLowerCase = new Map(available.map(tag => [tag.toLowerCase(), tag]));
  const wanted = (acceptLanguage ?? '')
    .split(',')
    .map(item => {
      const [tag, ...parameters] = item.trim().split(';');
      const weight = parameters.find(parameter =>
        parameter.trim().startsWith('q='),
      );
      return {
        tag: tag.toLowerCase(),
        weight: weight ? Number(weight.split('=')[1]) : 1,
      };
    })
    .filter(({tag, weight}) => tag && weight > 0)
    .sort((a, b) => b.weight - a.weight);
  for (const {tag} of wanted) {
    const subtags = tag.split('-');
    for (let length = subtags.length; length > 0; length--) {
      const match = byLowerCase.get(subtags.slice(0, length).join('-'));
      if (match) {
        return match;
      }
    }
  }
  return sourceLocale;
}

// Dates and times are read in UTC, so they read the same wherever they are formatted.
const formats = {
  date: {
    day: {dateStyle: 'long', timeZone: 'UTC'},
    minute: {dateStyle: 'long', timeStyle: 'short', timeZone: 'UTC'},
  },
} as const;

// Parsed messages are kept for as long as their catalogue is loaded.
const compiled = new WeakMap<object, Map<string, IntlMessageFormat>>();

/** One language's messages, ready to be put into words. */
export class Messages {
  readonly direction: 'ltr' | 'rtl';

  constructor(
    readonly locale: string,
    private readonly catalogue: Catalogue,
    private readonly coreCatalogue: CoreCatalogue = {},
  ) {
    this.direction = direction(locale);
    for (const each of [catalogue, coreCatalogue]) {
      if (!compiled.has(each)) {
        compiled.set(each, new Map());
      }
    }
  }

  private message(
    key: string,
    catalogue: Record<string, Message> = this.catalogue,
  ): IntlMessageFormat {
    const cache = compiled.get(catalogue)!;
    let message = cache.get(key);
    if (!message) {
      message = new IntlMessageFormat(catalogue[key], this.locale, formats);
      cache.set(key, message);
    }
    return message;
  }

  /** Says whether the core has words for a code. */
  hasCore(code: string): boolean {
    return Object.hasOwn(this.coreCatalogue, code);
  }

  /**
   * Returns the core's words for a code its result carried. A list among the
   * values is said as its items, joined.
   */
  core(code: string, params: Record<string, unknown> = {}): string {
    if (!this.hasCore(code)) {
      return this.text('core.unworded', {code});
    }
    const values = Object.fromEntries(
      Object.entries(params).map(([name, value]) => [
        name,
        Array.isArray(value)
          ? value.join(', ')
          : typeof value === 'object'
            ? JSON.stringify(value)
            : (value as string | number),
      ]),
    );
    return this.message(code, this.coreCatalogue).format(values) as string;
  }

  /** Returns a message as text. */
  text(key: MessageKey, values?: Values): string {
    return this.message(key).format(values) as string;
  }

  /**
   * Returns a message as runs of text, keeping apart each run a tag wraps.
   *
   * `tags` names the tags the caller will render, such as a link.
   */
  parts(key: MessageKey, tags: readonly string[], values?: Values): Part[] {
    const wrap = Object.fromEntries(
      tags.map(tag => [
        tag,
        (chunks: Array<string | Part>) => ({tag, text: chunks.join('')}),
      ]),
    );
    const formatted = this.message(key).format<Part>({...values, ...wrap});
    return Array.isArray(formatted) ? formatted : [formatted];
  }
}
