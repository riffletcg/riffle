import {readFileSync} from 'node:fs';
import {expect, test} from 'vitest';
import {
  cardName,
  mostCards,
  percent,
  rateCell,
  rateWords,
  when,
} from '../../ui/src/lib/format.ts';
import type {Rate, View} from '../../ui/src/lib/types.ts';

// What the library gives for a made-up session, written by its own tests.
const view = JSON.parse(
  readFileSync(new URL('../fixtures/view.json', import.meta.url), 'utf8'),
) as View;

test('a share is said as a whole percentage', () => {
  expect(percent(0.666)).toBe('67%');
  expect(percent(0)).toBe('0%');
});

test('a rate says what it was counted from, its share, and its interval', () => {
  const words = rateWords(view.records.all.matches);
  expect(words).toMatchObject({
    known: true,
    counted: '6 matches',
    share: '67%',
    range: '30% to 90%',
  });
  expect(rateWords(view.records.all.on_the_play).counted).toBe('5 games');
});

test('a rate counted from nothing has no share, and is never said as zero', () => {
  const none: Rate = {
    ...view.records.all.matches,
    wins: 0,
    n: 0,
    value: null,
    interval_low: null,
    interval_high: null,
  };
  expect(rateWords(none)).toEqual({known: false, counted: '0 matches'});
});

test('a rate in one cell gives wins of the count, the share, and its interval', () => {
  expect(rateCell(view.records.all.matches)).toBe('4 of 6, 67% (30% to 90%)');
  expect(rateCell({...view.records.all.matches, n: 0, value: null})).toBe(
    'None counted',
  );
});

test('one of something is counted in the singular', () => {
  const one: Rate = {...view.records.all.matches, n: 1};
  expect(rateWords(one).counted).toBe('1 match');
});

test('a card is said by its name where a catalog gave one, and by its number otherwise', () => {
  expect(cardName(70001, view.names)).toBe('Made-up Bear');
  expect(cardName(80001, view.names)).toBe('Card 80001');
  expect(cardName(80001, {80001: null})).toBe('Card 80001');
});

test('a deck is told by the cards it has most of, the most first', () => {
  const main = [
    {card: 70001, count: 4},
    {card: 70003, count: 32},
    {card: 70002, count: 24},
    {card: 80001, count: 1},
  ];
  expect(mostCards(main, view.names)).toBe(
    '32 Made-up Growth, 24 Made-up Forest, 4 Made-up Bear',
  );
  expect(mostCards(main, view.names, 1)).toBe('32 Made-up Growth');
});

test('a time that is not known is said so', () => {
  expect(when(undefined)).toBe('Not known');
  expect(when(null)).toBe('Not known');
  expect(when(1_767_312_000_000)).toMatch(/2026/);
});
