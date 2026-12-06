import {describe, expect, it} from 'vitest';
import {
  acquisitions,
  change,
  csvAsListText,
  toCsv,
  type Holding,
} from '#lib/collection.ts';
import {readCsv, writeCsv} from '#lib/csv.ts';
import {core, fixtureSearch} from './core.ts';

const ids = () => {
  let next = 0;
  return () => `lot-${++next}`;
};

async function added(text: string) {
  const data = await fixtureSearch('mtg');
  const resolved = core.resolve_list(
    core.parse_list('mtg', text),
    data.listNames,
    data.listProducts,
    data.release,
  );
  return {data, made: acquisitions(resolved, data, 'hand', ids())};
}

describe('CSV', () => {
  it('reads back what it wrote, quotes and line breaks included', () => {
    const rows = [{name: 'Fire // Ice', note: 'one "good" copy,\nsigned'}];
    expect(readCsv(writeCsv(['name', 'note'], rows))).toEqual(rows);
  });
});

describe('cards added as list text', () => {
  it('become one acquisition for each line that names a card', async () => {
    const {made} = await added('2 Sol Ring (C21) 263\n1 Lightning Bolt *F*');
    expect(made.transactions.map(t => t.holdings?.[0])).toEqual([
      expect.objectContaining({
        id: 'lot-1',
        product_id: 'sol-ring-c21-263',
        finish: 'nonfoil',
      }),
      expect.objectContaining({
        id: 'lot-2',
        product_id: 'lightning-bolt-sta-42',
        finish: 'foil',
      }),
    ]);
    expect(made.transactions.map(t => t.entries)).toEqual([
      [{holding_id: 'lot-1', qty: 2}],
      [{holding_id: 'lot-2', qty: 1}],
    ]);
  });

  it('leave a line no card matches out, and say so', async () => {
    const {made} = await added('1 Sol Ring\n1 Not A Card');
    expect(made.transactions).toHaveLength(1);
    expect(made.report.map(line => line.status)).toEqual([
      'matched',
      'unmatched',
    ]);
  });
});

it('adds copies by acquiring them and takes them by disposing of them', () => {
  expect([change('lot-1', 1).kind, change('lot-1', -1).kind]).toEqual([
    'acquire',
    'dispose',
  ]);
});

it('reads back the same printings from the collection file it writes', async () => {
  const {data, made} = await added('3 Sol Ring (M3C) 283\n1 Goblin Guide');
  const lots = made.transactions.map(t => ({
    id: t.holdings![0].id,
    quantity: t.entries[0].qty,
    record: t.holdings![0] as Holding,
  }));
  const file = toCsv(lots, [data]);
  const {listText, products} = csvAsListText(file, data);
  const resolved = core.resolve_list(
    core.parse_list('mtg', listText),
    data.listNames,
    data.listProducts,
    data.release,
  );
  for (const entry of resolved.entries) {
    entry.product_id = products.get(entry.entry.line) ?? entry.product_id;
  }
  const again = acquisitions(resolved, data, 'import', ids());
  expect(
    again.transactions.map(t => [t.holdings![0].product_id, t.entries[0].qty]),
  ).toEqual([
    ['sol-ring-m3c-283', 3],
    ['goblin-guide-zen-126', 1],
  ]);
});
