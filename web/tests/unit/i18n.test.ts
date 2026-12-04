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
