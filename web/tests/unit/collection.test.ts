import {describe, expect, it, vi} from 'vitest';
import {
  applied,
  bringCollection,
  bringIn,
  change,
  fileLots,
  ledgerChanges,
  ledgerRows,
  madeAt,
  moneyAccount,
  newLotId,
  printingCount,
  readingOf,
  shownPrinting,
  worth,
  type Lot,
  type Matching,
  type Printing,
} from '#lib/collection.ts';
import {printingCode} from '#lib/components/collection/printing.ts';
import {readCsv, writeCsv} from '#lib/csv.ts';
import type {Price} from '#lib/prices.ts';
import {core, fixtureSearch} from './core.ts';

vi.mock('$app/state', () => import('./page.ts'));

const ids = () => {
  let next = 0;
  return () => `lot-${++next}`;
};

async function brought(text: string, newId = ids(), game = 'mtg') {
  const data = await fixtureSearch(game);
  return {data, made: bringIn(core, game, data, text, 'hand', newId)};
}

/** Brings in a collection file over the made-up search dataset. */
async function broughtFile(text: string) {
  const [mtg, fab] = await Promise.all([
    fixtureSearch('mtg'),
    fixtureSearch('fab'),
  ]);
  return bringCollection(core.read_collection(text), {mtg, fab}, text, ids());
}

/** The lots the transactions brought in open. */
const lotsOf = (made: Awaited<ReturnType<typeof brought>>['made']): Lot[] =>
  applied([], made.transactions);

describe('CSV', () => {
  it('reads back what it wrote, quotes and line breaks included', () => {
    const rows = [{name: 'Fire // Ice', note: 'one "good" copy,\nsigned'}];
    expect(readCsv(writeCsv(['name', 'note'], rows))).toEqual(rows);
  });

  it('reads a header a spreadsheet began with a byte-order mark', () => {
    expect(readCsv('﻿name\r\nSol Ring\r\n')).toEqual([{name: 'Sol Ring'}]);
  });
});

describe('cards brought in as list text', () => {
  it('become one acquisition for each line that names a card, with the printing as collection.csv names it', async () => {
    const {made} = await brought('2 Sol Ring (C21) 263\n1 Lightning Bolt *F*');
    expect(made.transactions.map(t => t.holdings?.[0])).toEqual([
      expect.objectContaining({
        id: 'lot-1',
        product_id: 'sol-ring-c21-263',
        holding: {
          printing: expect.objectContaining({
            game: 'mtg',
            name: 'Sol Ring',
            set_code: 'C21',
            collector_number: '263',
          }),
          finish: 'normal',
        },
      }),
      expect.objectContaining({
        id: 'lot-2',
        product_id: 'lightning-bolt-sta-42',
        holding: expect.objectContaining({finish: 'foil'}),
      }),
    ]);
    expect(made.transactions.map(t => t.entries)).toEqual([
      [{holding_id: 'lot-1', qty: 2}],
      [{holding_id: 'lot-2', qty: 1}],
    ]);
  });

  it('report what each line matched, and every line no card matched', async () => {
    const {made} = await brought(
      '1 Sol Ring (C21) 263\n1 Not A Card\n0 Sol Ring',
    );
    expect(made.transactions).toHaveLength(1);
    expect(
      made.report.map(({line, status, printing}) => [
        line,
        status,
        printing && `${printing.name} ${printing.set_code}`,
      ]),
    ).toEqual([
      [1, 'matched', 'Sol Ring C21'],
      [2, 'unmatched', undefined],
      [3, 'unmatched', undefined],
    ]);
  });

  it('wait for a choice where a set and number fit several printings, the core saying why', async () => {
    const {made} = await brought(
      '1 Bravo, Showstopper (WTR) WTR001',
      ids(),
      'fab',
    );
    expect(made.transactions).toEqual([]);
    const [line] = made.report;
    expect(line.status).toBe('choose');
    expect(line.problems?.map(problem => problem.code)).toEqual([
      'list.printing_ambiguous',
    ]);
    expect(
      line.choices?.map(choice => [
        choice.product_id,
        choice.transaction.holdings?.[0].holding.printing.edition,
      ]),
    ).toEqual([
      ['wtr-001-alpha', 'alpha'],
      ['wtr-001-unlimited', 'unlimited'],
    ]);
  });

  it('are written to the ledger all at once', async () => {
    const {made} = await brought('1 Sol Ring\n'.repeat(500));
    const changes = ledgerChanges(made.transactions);
    expect(changes).toHaveLength(500);
    expect(new Set(changes.map(each => each.entity))).toEqual(
      new Set(['ledger_transactions']),
    );
  });
});

it('adds copies by acquiring them and takes them by disposing of them', () => {
  expect([change('lot-1', 1).kind, change('lot-1', -1).kind]).toEqual([
    'acquire',
    'dispose',
  ]);
});

describe('money paid and got for copies', () => {
  it('is stated on every line, the money account balancing the lot', () => {
    expect(
      change('lot-1', 2, {amount: '10.50', currency: 'USD'}).entries,
    ).toEqual([
      {holding_id: 'lot-1', qty: 2, amount: '10.50', currency: 'USD'},
      {account_id: moneyAccount, amount: '-10.50', currency: 'USD'},
    ]);
    expect(change('lot-1', -1, {amount: '8', currency: 'EUR'}).entries).toEqual(
      [
        {holding_id: 'lot-1', qty: -1, amount: '-8', currency: 'EUR'},
        {account_id: moneyAccount, amount: '8', currency: 'EUR'},
      ],
    );
    expect(
      change('lot-1', -1, {amount: '0', currency: 'EUR'}).entries[0],
    ).toMatchObject({amount: '0'});
  });

  it('gives the gains the core works out, first in, first out', async () => {
    const {made} = await brought('1 Sol Ring (C21) 263');
    const ledger = [
      ...made.transactions,
      change('lot-1', 2, {amount: '10', currency: 'USD'}, '2025-01-02'),
      change('lot-1', -1, {amount: '8', currency: 'USD'}, '2026-03-01'),
    ];
    ledger[0] = {...ledger[0], date: '2024-06-01'};
    const gains = core.ledger_gains(ledgerRows(ledger));
    expect(gains.problems ?? []).toEqual([]);
    // The copy bought first came at no stated cost, so its gain is unknown.
    expect(gains.lots).toEqual([
      expect.objectContaining({
        holding_id: 'lot-1',
        acquired_on: '2024-06-01',
        disposed_on: '2026-03-01',
        quantity: 1,
        long_term: true,
      }),
    ]);
    expect(gains.lots?.[0].gain).toBeUndefined();
  });
});

it('keeps a lot in the tab as the ledger does, an empty one with none', async () => {
  const {made} = await brought('2 Sol Ring (C21) 263\n1 Goblin Guide');
  const lots = applied(lotsOf(made), [change('lot-1', 1), change('lot-2', -1)]);
  expect(lots.map(lot => [lot.id, lot.quantity])).toEqual([
    ['lot-1', 3],
    ['lot-2', 0],
  ]);
});

describe('a file brought in', () => {
  it('is read as a collection file, as list text, or not at all', () => {
    expect(readingOf('ManaBox.csv', 'Name,Set code\r\n')).toBe('collection');
    expect(readingOf('deck.txt', '4 Lightning Bolt\n')).toBe('list');
    expect(readingOf('empty.csv', '\n')).toBeUndefined();
  });

  it('as collection.csv gives back the printings the collection wrote', async () => {
    const {made} = await brought(
      '3 Sol Ring (M3C) 283\n1 Goblin Guide',
      newLotId,
    );
    const file = core.collection_csv(fileLots(lotsOf(made))).text;
    expect(file.split('\n')[0]).toBe(
      'lot_id,game,card_id,name,set_code,edition,collector_number,art_variation,pitch,frame,border,promo,finish,language,condition,quantity,first_saved,last_changed',
    );
    const again = await broughtFile(file);
    expect(
      again.transactions.map(t => [
        t.holdings![0].product_id,
        t.entries[0].qty,
      ]),
    ).toEqual([
      ['sol-ring-m3c-283', 3],
      ['goblin-guide-zen-126', 1],
    ]);
  });

  it('as collection.csv gives back the Flesh and Blood printings it wrote, editions and art variations as they are', async () => {
    const {made} = await brought(
      '1 Bravo, Showstopper (WTR) WTR001\n2 Crippling Crush (WTR) WTR043',
      newLotId,
      'fab',
    );
    const unlimited = made.report[0].choices!.find(
      choice => choice.product_id === 'wtr-001-unlimited',
    )!;
    const lots = lotsOf({
      ...made,
      transactions: [unlimited.transaction, ...made.transactions],
    });
    const file = core.collection_csv(fileLots(lots)).text;
    expect(file).toContain(
      ',fab,WTR001,"Bravo, Showstopper",WTR,unlimited,WTR001,,',
    );
    expect(file).toMatch(/,fab,WTR043,[^\n]*,WTR,alpha,WTR043,extended_art,1,/);
    expect(lots.at(-1)!.record.holding.printing.pitch).toBe(1);
    const again = await broughtFile(file);
    expect(again.report.map(line => line.status)).toEqual([
      'matched',
      'matched',
    ]);
    expect(
      again.transactions.map(t => [
        t.holdings![0].product_id,
        t.holdings![0].holding,
      ]),
    ).toEqual(lots.map(lot => [lot.record.product_id, lot.record.holding]));
  });

  it('from another app is read in its layout, with each row’s language and condition', async () => {
    const made = await broughtFile(
      'Name,Set code,Collector number,Foil,Quantity,Condition,Language\n' +
        'Sol Ring,c21,263,foil,2,light_played,German\n' +
        'Sol Ring,c21,263,normal,x,near_mint,English\n',
    );
    expect(made.transactions.map(t => t.holdings![0])).toEqual([
      expect.objectContaining({
        product_id: 'sol-ring-c21-263',
        holding: {
          printing: expect.objectContaining({language: 'de'}),
          finish: 'foil',
          condition: 'moderately_played',
        },
      }),
    ]);
    expect(made.report.map(({line, status}) => [line, status])).toEqual([
      [2, 'matched'],
      [3, 'unmatched'],
    ]);
  });

  it('that no layout fits is reported at its header', async () => {
    const made = await broughtFile('Card,Count\nSol Ring,1\n');
    expect(made.transactions).toEqual([]);
    expect(made.report).toEqual([
      {line: 1, text: 'Card,Count', status: 'unmatched'},
    ]);
  });
});

describe('a lot written out', () => {
  it('has an id that says when it was made', () => {
    expect(madeAt(newLotId(1_765_000_000_123))).toBe(1_765_000_000_123);
    expect(madeAt('lot-1')).toBeUndefined();
  });

  it('was last changed when its row says, or on the day of the last transaction naming it', async () => {
    const id = newLotId(Date.parse('2026-12-01T10:00:00Z'));
    const {made} = await brought('2 Sol Ring (C21) 263', () => id);
    const [lot] = lotsOf(made);
    const record = {
      ...lot.record,
      first_saved: '2026-12-01T10:00:00.000Z',
      last_changed: '2026-12-01T10:00:00.000Z',
    };
    const [written] = fileLots(
      [{...lot, record}],
      [{...change(id, 1), date: '2026-12-05'}],
    );
    expect([
      written.first_saved,
      written.last_changed,
      written.holding.finish,
    ]).toEqual(['2026-12-01T10:00:00.000Z', '2026-12-05T00:00:00Z', 'normal']);
  });
});

describe('the collection’s value', () => {
  const price = (fields: Partial<Price>): Price => ({
    date: '2026-12-02',
    vendor: 'tcgplayer',
    source: 'tcgcsv',
    product_id: 'sol-ring-c21-263',
    finish: 'nonfoil',
    lang: 'en',
    condition_scale: 'tcgplayer',
    condition: 'NM',
    currency: 'USD',
    kind: 'sell',
    price: '1.000000',
    ...fields,
  });
  const vendors = {tcgplayer: {market: 'paper'}, goatbots: {market: 'mtgo'}};

  async function valued(prices: Price[], text = '2 Sol Ring (C21) 263') {
    const {data, made} = await brought(`${text}\n1 Goblin Guide`);
    const lots = lotsOf(made);
    const matched = new Map<string, Matching>(
      lots.map(({id, record}) => [
        id,
        {
          product_id: record.product_id!,
          item_id: data.itemOf.get(record.product_id!)!,
          marks: {},
        },
      ]),
    );
    return worth(
      lots,
      matched,
      new Map([['sol-ring', prices]]),
      vendors,
      'USD',
    );
  }

  it('is each lot’s copies at the lowest sell price in any condition, an unpriced lot unknown', async () => {
    const worth = await valued([
      price({condition: 'NM', price: '0.900000'}),
      price({condition: 'LP', price: '0.700000'}),
      price({kind: 'buy', price: '0.100000'}),
    ]);
    expect(worth.total).toBeCloseTo(1.4);
    expect(worth.unknown).toBe(1);
    expect([...worth.lots.values()]).toEqual([1.4, undefined]);
  });

  it('reads only the lot’s printing, finish, and market', async () => {
    const worth = await valued(
      [
        price({product_id: 'sol-ring-m3c-283', price: '0.100000'}),
        price({finish: 'foil', price: '0.200000'}),
        price({vendor: 'goatbots', price: '0.300000'}),
      ],
      '2 Sol Ring (C21) 263 *F*',
    );
    expect(worth.total).toBeCloseTo(0.4);
  });
});

describe('a Magic printing’s frame, border, and promo', () => {
  const typed: Printing = {
    game: 'mtg',
    name: 'Sol Ring',
    set_code: 'M3C',
    collector_number: '283',
    language: 'en',
  };
  const scanned: Printing = {
    ...typed,
    frame: '1997',
    border: 'white',
    promo: true,
  };

  it('never tell two printings apart', () => {
    expect(printingCount(core, [typed, scanned])).toBe(1);
    expect(
      printingCount(core, [
        typed,
        scanned,
        {...typed, collector_number: '284'},
      ]),
    ).toBe(2);
  });

  it('come from the release, for a printing typed in and a lot saved without them', async () => {
    const {made} = await brought('1 Lightning Bolt');
    const [lot] = lotsOf(made);
    expect(lot.record.holding.printing).toMatchObject({
      frame: '2015',
      border: 'borderless',
      promo: true,
    });
    const saved = {
      ...lot,
      record: {
        ...lot.record,
        holding: {...lot.record.holding, printing: typed},
      },
    };
    expect(
      shownPrinting(saved, {
        product_id: 'sol-ring-m3c-283',
        item_id: 'sol-ring',
        marks: {frame: '2015', border: 'black', promo: false},
      }),
    ).toEqual({...typed, frame: '2015', border: 'black', promo: false});
  });

  it('are named in a label only where they are not the usual', () => {
    const named = (printing: Printing) =>
      JSON.parse(printingCode(printing).replace('collection.code ', ''));
    expect(named(scanned)).toMatchObject({
      frame: '1997',
      border: 'white',
      promo: 'true',
    });
    expect(
      named({...typed, frame: '2015', border: 'black', promo: false}),
    ).toMatchObject({frame: 'none', border: 'none', promo: 'false'});
    expect(named(typed)).toMatchObject({
      frame: 'none',
      border: 'none',
      promo: 'false',
      pitch: 'none',
    });
    expect(named({...typed, pitch: 2})).toMatchObject({pitch: '2'});
  });
});
