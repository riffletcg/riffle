import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  direction,
  loadCatalogue,
  locales,
  Messages,
  resolveLocale,
} from '#lib/i18n.ts';

describe('choosing a language', () => {
  const available = ['en', 'fr', 'pt-BR'];

  it.each([
    {asked: 'fr', answer: 'fr', rule: 'the language the reader asks for'},
    {
      asked: 'fr-CA',
      answer: 'fr',
      rule: 'the nearest language to a regional one',
    },
    {
      asked: 'PT-br',
      answer: 'pt-BR',
      rule: 'a language in whatever case it is asked for',
    },
    {
      asked: 'de, fr;q=0.8, en;q=0.9',
      answer: 'en',
      rule: 'the language the reader ranks highest',
    },
    {asked: 'fr;q=0, en', answer: 'en', rule: 'no language the reader refuses'},
    {asked: 'de', answer: 'en', rule: 'English when it lacks the language'},
    {asked: null, answer: 'en', rule: 'English when the reader names none'},
  ])('answers $asked with $answer: $rule', ({asked, answer}) => {
    expect(resolveLocale(asked, available)).toBe(answer);
  });

  it('has English', () => {
    expect(locales).toContain('en');
  });
});

describe('the direction of a language', () => {
  it.each([
    ['en', 'ltr'],
    ['ar', 'rtl'],
    ['he', 'rtl'],
    ['en-XA', 'ltr'],
    ['en-XB', 'rtl'],
  ])('is, for %s, %s', (locale, expected) => {
    expect(direction(locale)).toBe(expected);
  });
});

describe('a message', async () => {
  const messages = new Messages('en', await loadCatalogue('en'));

  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it('takes its values', () => {
    expect(messages.text('layout.title', {page: 'Data'})).toBe('Data · Riffle');
  });

  it('chooses its words by a value', () => {
    expect(messages.text('error.title', {status: 404})).toBe('Page not found');
    expect(messages.text('error.title', {status: 500})).toBe(
      'Something went wrong',
    );
  });

  it('shows a date as the same day wherever it is formatted', () => {
    vi.stubEnv('TZ', 'America/Los_Angeles');
    const updated = new Date('2026-12-02');
    expect(messages.text('document.updated', {updated})).toBe(
      'Last updated December 2, 2026.',
    );
  });

  it('keeps apart the words a tag wraps, so that they can become a link', () => {
    expect(messages.parts('error.home', ['home'])).toEqual([
      {tag: 'home', text: 'Go to Riffle’s home page'},
    ]);
    expect(messages.parts('home.rules.more', ['promises'])).toEqual([
      {tag: 'promises', text: 'Read Riffle’s promises'},
      '.',
    ]);
  });
});

describe('a number', async () => {
  const english = new Messages('en', await loadCatalogue('en'));
  const german = new Messages('de', await loadCatalogue('en'));

  it('is written to at most two decimal places', () => {
    expect(english.number(1234.567)).toBe('1,234.57');
    expect(english.number(12)).toBe('12');
  });

  it('is written as a percentage when it is a share', () => {
    expect(english.percent(0.1234)).toBe('12.3%');
  });

  it('is written as money in the currency it is in', () => {
    expect(english.money(3.5, 'USD')).toBe('$3.50');
    expect(english.money(3.5, 'EUR')).toBe('€3.50');
  });

  it('is written as money to its currency’s minor unit, rounded half to even as the core rounds', () => {
    expect(english.money('2.125000', 'USD')).toBe('$2.12');
    expect(english.money('2.135000', 'USD')).toBe('$2.14');
    expect(english.money('1234.5', 'JPY')).toBe('¥1,234');
    expect(english.money('0.125', 'TIX')).toBe('TIX\u00a00.12');
  });

  it('is written as a size in the largest unit it fills', () => {
    expect(english.size(512)).toBe('512B');
    expect(english.size(1_234_567)).toBe('1.2MB');
  });

  it('is written as the reader’s language writes it', () => {
    expect(german.number(1234.5)).toBe('1.234,5');
    expect(german.money(3.5, 'EUR')).toBe('3,50\u00a0€');
  });

  it('is unknown when it is not finite', () => {
    expect(english.number(Number.NaN)).toBe('Unknown');
    expect(english.percent(Number.POSITIVE_INFINITY)).toBe('Unknown');
  });
});
