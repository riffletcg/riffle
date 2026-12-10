import {readFileSync} from 'node:fs';
import {IntlMessageFormat} from 'intl-messageformat';
import {expect, test} from 'vitest';
import english from '../../ui/messages/en.json';
import type {
  LogState,
  Opened,
  Rarity,
  Standing,
} from '../../ui/src/lib/types.ts';
import {locale, t, type MessageKey} from '../../ui/src/lib/words.ts';

const keys = Object.keys(english) as MessageKey[];

test('every message is well-formed MessageFormat', () => {
  for (const key of keys) {
    expect(
      () => new IntlMessageFormat(english[key], locale),
      key,
    ).not.toThrow();
  }
});

test('a message takes its values and its plural', () => {
  expect(t('status.following', {path: '/a/log'})).toBe(
    'Following the log at /a/log.',
  );
  expect(t('status.read', {lines: 1, unknown: 2})).toBe(
    'The last reading had 1 line. Of the game’s messages among them, 2 were not understood.',
  );
});

test('a run of wins or losses is said as one', () => {
  expect(t('sessions.streak', {won: 'true', matches: 3})).toBe(
    'You have won your last 3 matches.',
  );
  expect(t('sessions.streak', {won: 'false', matches: 1})).toBe(
    'You have lost your last match.',
  );
});

test('every state of a log and every kind of file has its words', () => {
  const states: LogState[] = [
    'not_allowed',
    'no_usual_place',
    'missing',
    'too_large',
    'unreadable',
    'following',
  ];
  const files: Opened['what'][] = [
    'settings',
    'window',
    'catalog',
    'wanted',
    'log',
  ];
  const standings: Standing[] = ['working', 'degraded', 'broken', 'unverified'];
  const rarities: Rarity[] = ['basic', 'common', 'uncommon', 'rare', 'mythic'];
  const needed = [
    ...states.map(state => `status.${state}`),
    ...standings.map(standing => `status.${standing}`),
    ...files.map(what => `privacy.what.${what}`),
    ...rarities.map(rarity => `rarity.${rarity}`),
  ];
  expect(keys).toEqual(expect.arrayContaining(needed));
});

test('every message is used by a page, and every page’s message exists', () => {
  const source = (path: string) =>
    readFileSync(new URL(`../../ui/src/${path}`, import.meta.url), 'utf8');
  const pages = [
    'App.svelte',
    'Overlay.svelte',
    'lib/format.ts',
    'parts/Cards.svelte',
    'parts/Collection.svelte',
    'parts/Crafting.svelte',
    'parts/Drafts.svelte',
    'parts/Interval.svelte',
    'parts/Matches.svelte',
    'parts/Privacy.svelte',
    'parts/RateCells.svelte',
    'parts/Rates.svelte',
    'parts/Sessions.svelte',
    'parts/Status.svelte',
  ]
    .map(source)
    .join('\n');
  // A key written out in full, or the start of one that is finished from data.
  const whole = [...pages.matchAll(/'([a-z_]+(?:\.[a-z_]+)+)'/g)].map(
    found => found[1],
  );
  const starts = [...pages.matchAll(/`([a-z_.]+\.)\$\{/g)].map(
    found => found[1],
  );
  const missing = whole.filter(key => !(key in english));
  expect(missing).toEqual([]);
  const unused = keys.filter(
    key => !whole.includes(key) && !starts.some(start => key.startsWith(start)),
  );
  expect(unused).toEqual([]);
});
