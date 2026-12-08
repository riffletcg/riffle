/**
 * The made-up market: a few prices of the made-up catalog's printings, laid
 * out as the release step lays out the market: a manifest, a CSV of each small
 * table, and one JSON file for each item holding its printings' prices on
 * their newest day.
 */
import {writeCsv} from '../../src/lib/csv.ts';
import type {Price} from '../../src/lib/prices.ts';
import type {Card} from './catalog.ts';
import {day, json, manifest, text, type Files} from './dataset.ts';

const vendors = [
  ['tcgplayer', 'TCGplayer', 'paper', 'USD', 'tcgcsv'],
  ['cardmarket', 'Cardmarket', 'paper', 'EUR', 'cardmarket'],
  ['goatbots', 'GoatBots', 'mtgo', 'TIX', 'goatbots'],
].map(([vendor, name, market, currency, source]) => ({
  vendor,
  name,
  market,
  currency,
  source,
  attribution: `Prices are from ${name}.`,
  affiliate: 'false',
  updated_at: day,
}));

const currencies = [
  {currency: 'USD', name: 'United States dollar', kind: 'money'},
  {currency: 'EUR', name: 'Euro', kind: 'money'},
  {currency: 'GBP', name: 'Pound sterling', kind: 'money'},
  {currency: 'TIX', name: 'Magic Online event ticket', kind: 'in_game'},
];

const grades = [
  ['any', 'any', 'Any condition'],
  ['tcgplayer', 'NM', 'Near Mint'],
  ['tcgplayer', 'LP', 'Lightly Played'],
].map(([scale, grade, label], at) => ({scale, grade, rank: at, label}));

/** The European Central Bank's rates, each against the euro; the dollar's on two days. */
const rates = [
  ['2026-12-01', 'USD', '1.05000000'],
  ['2026-12-02', 'USD', '1.08000000'],
  ['2026-12-02', 'GBP', '0.80000000'],
].map(([date, to, rate]) => ({
  date,
  from_currency: 'EUR',
  to_currency: to,
  rate,
  source: 'ecb',
}));

/** One price, as the `prices` table writes it, with what the tests vary given. */
function price(
  product_id: string,
  vendor: string,
  amount: string,
  fields: Partial<Price> = {},
) {
  const sold = vendors.find(each => each.vendor === vendor)!;
  return {
    date: '2026-12-02',
    vendor,
    source: sold.source,
    product_id,
    finish: 'nonfoil',
    lang: 'en',
    condition_scale: 'any',
    condition: 'any',
    currency: sold.currency,
    kind: 'sell',
    price: amount,
    qty: null,
    capture_sha256: '0'.repeat(64),
    game_id: 'mtg',
    updated_at: day,
    ...fields,
  };
}

const nearMint = {condition_scale: 'tcgplayer', condition: 'NM'};
const played = {condition_scale: 'tcgplayer', condition: 'LP'};

/** Each priced item's prices; a printing left out, such as Sol Ring's foil at Cardmarket, has no known price. */
const items: Record<string, Record<string, unknown[]>> = {
  'sol-ring': {
    prices: [
      price('sol-ring-m3c-283', 'tcgplayer', '1.250000', nearMint),
      price('sol-ring-m3c-283', 'tcgplayer', '1.050000', played),
      price('sol-ring-m3c-283', 'tcgplayer', '3.500000', {
        ...nearMint,
        finish: 'foil',
      }),
      price('sol-ring-m3c-283', 'cardmarket', '1.100000'),
      price('sol-ring-m3c-283', 'goatbots', '0.020000'),
      price('sol-ring-m3c-283', 'goatbots', '0.010000', {kind: 'buy'}),
      price('sol-ring-c21-263', 'tcgplayer', '0.900000', {
        ...nearMint,
        date: '2026-12-01',
      }),
    ],
    graded_prices: [
      {
        date: '2026-12-02',
        vendor: 'tcgplayer',
        source: 'tcgcsv',
        product_id: 'sol-ring-m3c-283',
        finish: 'nonfoil',
        grader: 'PSA',
        grade: '10',
        currency: 'USD',
        kind: 'sell',
        price: '40.000000',
        qty: null,
        capture_sha256: '0'.repeat(64),
        game_id: 'mtg',
        updated_at: day,
      },
    ],
  },
  'lightning-bolt': {
    prices: [price('lightning-bolt-sta-42', 'tcgplayer', '2.000000', nearMint)],
  },
};

/** Returns the market's files, as the release step writes them, for the cards it prices. */
export function marketFiles(version: string, all: Card[]): Files {
  const files: Files = new Map();
  files.set('manifest.json', json(manifest('market', version)));
  const tables = {
    vendors,
    currencies,
    condition_scales: grades,
    rates,
  };
  for (const [table, rows] of Object.entries(tables)) {
    files.set(`${table}.csv`, text(writeCsv(Object.keys(rows[0]), rows)));
  }
  for (const card of all) {
    const priced = items[card.row.id];
    if (priced) {
      files.set(`items/${card.row.id}.json`, json(priced));
    }
  }
  return files;
}

/** A printing's prices by day, as the service's history gives them, for the tests' stand-in service. */
export const history = {
  'sol-ring-m3c-283': [
    ['2026-11-30', 'tcgplayer', '1.400000'],
    ['2026-12-01', 'tcgplayer', '1.300000'],
    ['2026-12-02', 'tcgplayer', '1.050000'],
    ['2026-12-01', 'cardmarket', '1.150000'],
    ['2026-12-02', 'cardmarket', '1.100000'],
  ].map(([date, vendor, amount]) => ({
    date,
    vendor,
    finish: 'nonfoil',
    currency: vendor === 'cardmarket' ? 'EUR' : 'USD',
    price: amount,
    kind: 'sell',
  })),
};
