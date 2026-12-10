/**
 * The site's own words: a folder for each language under `messages/`, and in
 * it a file for each area of the site, such as `messages/en/cards.json`.
 *
 * A message is written in ICU MessageFormat. A language is added by adding
 * its folder with the same files. The build joins each language's files into
 * one, so a reader downloads only their language's words, in one file.
 */
import type {MessageFormatElement} from '@formatjs/icu-messageformat-parser';
import {IntlMessageFormat} from 'intl-messageformat';
import type account from '../../messages/en/account.json';
import type cards from '../../messages/en/cards.json';
import type collection from '../../messages/en/collection.json';
import type data from '../../messages/en/data.json';
import type events from '../../messages/en/events.json';
import type home from '../../messages/en/home.json';
import type legal from '../../messages/en/legal.json';
import type lists from '../../messages/en/lists.json';
import type metagame from '../../messages/en/metagame.json';
import type moderation from '../../messages/en/moderation.json';
import type notifications from '../../messages/en/notifications.json';
import type overlays from '../../messages/en/overlays.json';
import type photos from '../../messages/en/photos.json';
import type playtest from '../../messages/en/playtest.json';
import type prices from '../../messages/en/prices.json';
import type rules from '../../messages/en/rules.json';
import type search from '../../messages/en/search.json';
import type site from '../../messages/en/site.json';
import type social from '../../messages/en/social.json';
import type tools from '../../messages/en/tools.json';
import type trades from '../../messages/en/trades.json';

/** Every English message, from all the areas' files. */
type English = typeof account &
  typeof cards &
  typeof collection &
  typeof data &
  typeof events &
  typeof home &
  typeof legal &
  typeof lists &
  typeof metagame &
  typeof moderation &
  typeof notifications &
  typeof overlays &
  typeof photos &
  typeof playtest &
  typeof prices &
  typeof rules &
  typeof search &
  typeof site &
  typeof social &
  typeof tools &
  typeof trades;

export type MessageKey = keyof English;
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

type Words = Record<MessageKey, string>;

const files = import.meta.glob<Words>('../../messages/*/*.json', {
  import: 'default',
});
// Each language's area files, by the folder they are in.
const loaders = new Map<string, Array<() => Promise<Words>>>();
for (const [path, load] of Object.entries(files)) {
  const locale = path.split('/').at(-2)!;
  loaders.set(locale, [...(loaders.get(locale) ?? []), load]);
}

/** The languages the site has words for. */
export const locales = [...loaders.keys()];

/** Loads one language's messages as they are written, every area's together. */
export async function loadWords(locale: string): Promise<Words> {
  const areas = await Promise.all(loaders.get(locale)!.map(load => load()));
  return Object.assign({}, ...areas);
}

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
    return pseudoCatalogue(locale, english as Words);
  }
  return (await coreLoaders.get(locale)?.()) ?? english;
}

/** Loads one language's messages. */
export async function loadCatalogue(locale: string): Promise<Catalogue> {
  if (pseudoTags.includes(locale)) {
    const {pseudoCatalogue} = await import('./pseudo.ts');
    return pseudoCatalogue(locale, await loadWords(sourceLocale));
  }
  return loadWords(locale);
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
    month: {year: 'numeric', month: 'long', timeZone: 'UTC'},
  },
} as const;

// A size is written in the largest of these units it fills.
const sizeUnits = ['byte', 'kilobyte', 'megabyte', 'gigabyte'] as const;

// Parsed messages are kept for as long as their catalogue is loaded.
const compiled = new WeakMap<object, Map<string, IntlMessageFormat>>();

/** One language's messages, ready to be put into words. */
export class Messages {
  readonly direction: 'ltr' | 'rtl';
  // Each way of writing a number is made once, by its options.
  private readonly numberFormats = new Map<string, Intl.NumberFormat>();
  private listFormat: Intl.ListFormat | undefined;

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

  /** Says whether the site has words for a key. */
  has(key: string): key is MessageKey {
    return Object.hasOwn(this.catalogue, key);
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

  // A decimal string is written exactly, whatever its length, as the core
  // gives an exact count past what a JavaScript number holds.
  private written(
    value: number | string,
    options: Intl.NumberFormatOptions,
  ): string {
    if (
      typeof value === 'string'
        ? !/^-?\d+(\.\d+)?$/.test(value)
        : !Number.isFinite(value)
    ) {
      return this.text('value.unknown');
    }
    const key = JSON.stringify(options);
    let format = this.numberFormats.get(key);
    if (!format) {
      format = new Intl.NumberFormat(this.locale, options);
      this.numberFormats.set(key, format);
    }
    // A string reaches here only as a plain decimal, which the format writes exactly.
    return format.format(value as Intl.StringNumericLiteral);
  }

  /** Joins items as the language says a list of them, such as "a, b, and c". */
  list(items: readonly string[]): string {
    this.listFormat ??= new Intl.ListFormat(this.locale);
    return this.listFormat.format(items);
  }

  /**
   * Writes a number, to at most two decimal places. This and the writers
   * below write a number that is not finite as unknown.
   */
  number(value: number | string): string {
    return this.written(value, {maximumFractionDigits: 2});
  }

  /** Writes a share from 0 to 1 as a percentage, to at most one decimal place. */
  percent(share: number): string {
    return this.written(share, {style: 'percent', maximumFractionDigits: 1});
  }

  /**
   * Writes an amount of money in a currency named by its ISO 4217 code, such
   * as `USD`, to that currency's minor unit (two places for dollars, none
   * for yen), rounding half to even as the core does. A decimal string, as
   * the core gives money, is rounded from its exact value. A code ISO 4217
   * does not hold, such as `TIX`, is written as the code, to two places.
   */
  money(amount: number | string, currency: string): string {
    return this.written(amount, {
      style: 'currency',
      currency,
      roundingMode: 'halfEven',
    });
  }

  /** Writes a number of bytes in the largest unit it fills, as a reader would say it. */
  size(bytes: number): string {
    const step = Math.min(
      sizeUnits.length - 1,
      Math.max(0, Math.floor(Math.log10(bytes) / 3)),
    );
    return this.written(bytes / 1000 ** step, {
      style: 'unit',
      unit: sizeUnits[step],
      unitDisplay: 'narrow',
      maximumFractionDigits: step ? 1 : 0,
    });
  }
}
