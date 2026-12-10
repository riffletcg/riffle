import {describe, expect, it} from 'vitest';
import {
  convert,
  firstDay,
  lowestSell,
  newestRates,
  series,
  type Price,
  type Rate,
} from '#lib/prices.ts';

const price = (fields: Partial<Price>): Price => ({
  date: '2026-12-02',
  vendor: 'tcgplayer',
  source: 'tcgcsv',
  product_id: 'sol-ring-m3c-283',
  finish: 'nonfoil',
  lang: 'en',
  condition_scale: 'any',
  condition: 'any',
  currency: 'USD',
  kind: 'sell',
  price: '1.250000',
  ...fields,
});

const rate = (to: string, value: string, date = '2026-12-02'): Rate => ({
  date,
  from_currency: 'EUR',
  to_currency: to,
  rate: value,
  source: 'ecb',
});

describe('a copy’s value', () => {
  const prices = [
    price({condition_scale: 'tcgplayer', condition: 'NM', price: '1.500000'}),
    price({condition_scale: 'tcgplayer', condition: 'LP', price: '1.100000'}),
    price({kind: 'buy', price: '0.500000'}),
    price({finish: 'foil', price: '4.000000'}),
    price({product_id: 'sol-ring-c21-263', price: '0.900000'}),
  ];

  it('is the lowest sell price in any condition, never a buy price', () => {
    expect(
      lowestSell(prices, {product_id: 'sol-ring-m3c-283', finish: 'nonfoil'}),
    ).toBe(1.1);
  });

  it('can be asked for in one condition', () => {
    expect(
      lowestSell(prices, {
        product_id: 'sol-ring-m3c-283',
        finish: 'nonfoil',
        condition: 'NM',
      }),
    ).toBe(1.5);
  });

  it('is unknown, not zero, when no price matches', () => {
    expect(lowestSell(prices, {currency: 'EUR'})).toBeUndefined();
  });
});

describe('an amount in another currency', () => {
  const rates = newestRates([
    rate('USD', '1.05000000', '2026-12-01'),
    rate('USD', '1.08000000'),
    rate('GBP', '0.80000000'),
  ]);

  it('uses each pair’s newest rate', () => {
    expect(rates).toHaveLength(2);
    expect(convert(10, 'EUR', 'USD', rates)).toBeCloseTo(10.8);
  });

  it('reads a rate either way round, and through the euro', () => {
    expect(convert(10.8, 'USD', 'EUR', rates)).toBeCloseTo(10);
    expect(convert(10.8, 'USD', 'GBP', rates)).toBeCloseTo(8);
  });

  it('is unknown when no rate links the two', () => {
    expect(convert(1, 'TIX', 'USD', rates)).toBeUndefined();
    expect(convert(1, 'TIX', 'TIX', rates)).toBe(1);
  });
});

describe('a price history', () => {
  it('draws one line for each vendor, finish, and currency, each day’s lowest, oldest first', () => {
    const point = (date: string, value: string, finish = 'nonfoil') => ({
      date,
      vendor: 'tcgplayer',
      finish,
      currency: 'USD',
      price: value,
    });
    expect(
      series([
        point('2026-12-02', '1.20'),
        point('2026-12-01', '1.40'),
        point('2026-12-01', '1.30'),
        point('2026-12-01', '4.00', 'foil'),
      ]),
    ).toEqual([
      {
        vendor: 'tcgplayer',
        finish: 'foil',
        currency: 'USD',
        days: [{date: '2026-12-01', amount: 4}],
      },
      {
        vendor: 'tcgplayer',
        finish: 'nonfoil',
        currency: 'USD',
        days: [
          {date: '2026-12-01', amount: 1.3},
          {date: '2026-12-02', amount: 1.2},
        ],
      },
    ]);
  });
});

describe('the first day of a history', () => {
  it('is a calendar date, or none', () => {
    expect(firstDay('2026-11-01')).toBe('2026-11-01');
    for (const asked of [null, '', '2026-02-30', '2026-1-01', 'yesterday']) {
      expect(firstDay(asked)).toBeUndefined();
    }
  });
});
