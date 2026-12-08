import {describe, expect, it} from 'vitest';
import {pdf, wrap} from '#lib/download.ts';
import {
  clients,
  compare,
  finish,
  ownedCounts,
  playtestSlips,
  recount,
  registered,
  registrationSheet,
} from '#lib/lists.ts';
import type {LotRecord} from '#lib/collection.ts';
import {currenciesOf, type Price} from '#lib/prices.ts';
import {share} from '#lib/statistics.ts';
import {core, fixtureSearch} from './core.ts';

const text = '1 Sol Ring\n4 Lightning Bolt\n\n2 Goblin Guide';
const parsed = (list: string, game = 'mtg') => core.parse_list(game, list);

describe('one edit to a list’s text', () => {
  const bolt = parsed(text).entries[1];

  it('changes the count on the line', () => {
    expect(recount(text, bolt, 1)).toBe(
      '1 Sol Ring\n5 Lightning Bolt\n\n2 Goblin Guide',
    );
  });

  it('removes the line when no copy is left', () => {
    expect(recount(text, bolt, -4)).toBe('1 Sol Ring\n\n2 Goblin Guide');
  });
});

// A blank line starts the sideboard.
it('says what changed between two versions of a list', () => {
  expect(compare(parsed(text), parsed('2 Sol Ring\n4 Lightning Bolt'))).toEqual(
    [
      {section: 'main', name: 'Sol Ring', before: 1, after: 2},
      {section: 'sideboard', name: 'Goblin Guide', before: 2, after: 0},
    ],
  );
});

describe('what a list lacks and what finishing it costs', async () => {
  const data = await fixtureSearch('mtg');
  const resolved = core.resolve_list(
    parsed(
      '4 Lightning Bolt\n1 Sol Ring\nSideboard\n2 Lightning Bolt\nMaybeboard\n1 Goblin Guide',
    ),
    data.listNames,
    data.listProducts,
    data.release,
  );
  const offer = (vendor: string, item: string, price: string): Price => ({
    date: '2026-12-02',
    vendor,
    source: vendor,
    product_id: item,
    finish: 'nonfoil',
    lang: 'en',
    condition_scale: 'any',
    condition: 'any',
    currency: 'USD',
    kind: 'sell',
    price,
  });
  const offers = new Map([
    [
      'lightning-bolt',
      [
        offer('cardkingdom', 'lightning-bolt', '0.60'),
        offer('tcgplayer', 'lightning-bolt', '0.50'),
        {...offer('tcgplayer', 'lightning-bolt', '0.10'), kind: 'buy'},
        {...offer('cardmarket', 'lightning-bolt', '0.20'), currency: 'EUR'},
      ],
    ],
    ['sol-ring', [offer('cardkingdom', 'sol-ring', '1.50')]],
  ]);
  const lots = [
    {id: 'a', quantity: 5, record: lot('lightning-bolt-sta-42')},
    {id: 'b', quantity: 3, record: {...lot('sol-ring-m3c-283'), proxy: true}},
    {
      id: 'c',
      quantity: 2,
      record: {...lot('sol-ring-c21-263'), market: 'mtgo'},
    },
  ];
  const itemOf = new Map(
    lots.map(({id, record}) => [id, data.itemOf.get(record.product_id!)!]),
  );
  const owned = ownedCounts(lots, itemOf, 'paper');
  const finished = finish(resolved.entries, owned, offers, 'USD');

  it('counts copies held for the market, and never a proxy', () => {
    expect(owned).toEqual(new Map([['lightning-bolt', 5]]));
  });

  it('gives the copies held to the lines in order, and leaves out the maybeboard', () => {
    expect(
      finished.lines.map(({name, owned, lacking}) => [name, owned, lacking]),
    ).toEqual([
      ['Lightning Bolt', 4, 0],
      ['Sol Ring', 0, 1],
      ['Lightning Bolt', 1, 1],
    ]);
    expect(finished.lacking).toBe(2);
  });

  it('prices each lacking line at the cheapest copy for sale, with its vendor', () => {
    expect(finished.lines.map(line => line.offer?.vendor)).toEqual([
      undefined,
      'cardkingdom',
      'tcgplayer',
    ]);
    expect(finished.cost).toBeCloseTo(2);
    expect(finished.unpriced).toBe(0);
  });

  it('prices buying everything from one vendor, the vendors that sell it all first', () => {
    expect(finished.baskets).toEqual([
      {vendor: 'cardkingdom', cost: 2.1, complete: true},
      {vendor: 'tcgplayer', cost: 0.5, complete: false},
    ]);
  });

  it('says which lines no vendor sells in the currency', () => {
    const euros = finish(resolved.entries, owned, offers, 'EUR');
    expect(euros.unpriced).toBe(1);
    expect(euros.cost).toBeCloseTo(0.2);
  });

  it('names the currencies of the offers for sale, the most common first', () => {
    expect(currenciesOf(offers.values())).toEqual(['USD', 'EUR']);
  });
});

function lot(product_id: string): LotRecord {
  return {
    holding: {
      printing: {game: 'mtg', name: product_id, set_code: '', language: 'en'},
      finish: 'normal',
    },
    first_saved: '2026-12-01T00:00:00Z',
    last_changed: '2026-12-01T00:00:00Z',
    product_id,
    market: 'paper',
    proxy: false,
    source: 'hand',
  };
}

describe('a list written for another program', () => {
  const deck =
    'Commander\n1 Sol Ring\nDeck\n4 Lightning Bolt (STA) 42\nCreatures:\n2 Goblin Guide\nSideboard\n1 Black Lotus\nMaybeboard\n1 Counterspell';

  it.each(['arena', 'mtgo'])(
    'reads back the same cards through the core from %s’s text',
    name => {
      const written = clients[name].write(parsed(deck));
      const back = core.parse_list('mtg', written);
      expect(back.problems ?? []).toEqual([]);
      const cards = (list: typeof back) =>
        list.entries
          .map(entry => `${entry.count} ${entry.name}`)
          .sort()
          .join('\n');
      expect(cards(back)).toBe(
        '1 Black Lotus\n1 Sol Ring\n2 Goblin Guide\n4 Lightning Bolt',
      );
    },
  );

  it('keeps the sections Arena knows, and each printing the list names', () => {
    expect(clients.arena.write(parsed(deck))).toBe(
      'Commander\n1 Sol Ring\n\nDeck\n4 Lightning Bolt (STA) 42\n2 Goblin Guide\n\nSideboard\n1 Black Lotus',
    );
  });

  it('puts the commander in Magic Online’s sideboard', () => {
    expect(clients.mtgo.write(parsed(deck))).toBe(
      '4 Lightning Bolt\n2 Goblin Guide\n\n1 Sol Ring\n1 Black Lotus',
    );
  });

  it('writes a Flesh and Blood deck that reads back the same', () => {
    const fab =
      'Hero: Bravo, Showstopper\nWeapons: Anothos\n\n(3) Sink Below (red)\n(2) Sink Below (blue)\nSideboard:\n(1) Snatch (red)';
    const written = clients.fabdb.write(parsed(fab, 'fab'));
    expect(written).toBe(
      'Hero: Bravo, Showstopper\nWeapons: Anothos\n\n(3) Sink Below (red)\n(2) Sink Below (blue)\n\nSideboard:\n(1) Snatch (red)',
    );
    expect(compare(parsed(fab, 'fab'), parsed(written, 'fab'))).toEqual([]);
  });
});

describe('a registration sheet', () => {
  const list = parsed(
    'Commander\n1 Sol Ring\nDeck\n2 Lightning Bolt\n2 Goblin Guide\n2 Lightning Bolt\nSideboard\n1 Black Lotus',
  );

  it('lists each card once by name, with the commander in the deck', () => {
    expect(registered(list)).toEqual({
      main: [
        {name: 'Goblin Guide', count: 2},
        {name: 'Lightning Bolt', count: 4},
        {name: 'Sol Ring', count: 1},
      ],
      sideboard: [{name: 'Black Lotus', count: 1}],
    });
  });

  it('runs a long list on to another page', () => {
    const long = parsed(
      Array.from({length: 100}, (_v, at) => `1 Card ${at}`).join('\n'),
    );
    const words = {
      title: 'Sheet',
      fields: ['Name', 'Event'],
      main: 'Main',
      sideboard: 'Side',
      mainTotal: 'Main total',
      sideboardTotal: 'Side total',
    };
    const sheets = registrationSheet(long, words);
    expect(sheets).toHaveLength(2);
    const shown = sheets.flatMap(sheet => sheet.words.map(each => each.text));
    expect(shown).toContain('Card 99');
    expect(shown).toContain('Main total 100');
  });
});

describe('playtest slips', () => {
  it('makes one slip for each copy, nine to a page, each marked', () => {
    const sheets = playtestSlips(
      Array.from({length: 10}, () => ({
        name: 'Sol Ring',
        text: '{T}: Add {C}{C}.',
      })),
      'Playtest card',
    );
    expect(sheets.map(sheet => sheet.boxes?.length)).toEqual([9, 1]);
    expect(
      sheets[1].words.filter(each => each.text === 'Playtest card'),
    ).toHaveLength(1);
  });
});

describe('a PDF made in the browser', () => {
  const file = new TextDecoder('windows-1252').decode(
    pdf([{words: [{x: 10, y: 20, size: 9, text: 'Lim-Dûl (1) \\ ✓ ’'}]}]),
  );

  it('points its table to each object where it starts', () => {
    const start = Number(/startxref\n(\d+)/.exec(file)![1]);
    expect(file.slice(start, start + 4)).toBe('xref');
    const offsets = [...file.slice(start).matchAll(/^(\d{10}) 00000 n $/gm)];
    expect(offsets).toHaveLength(6);
    offsets.forEach(([, offset], at) => {
      expect(file.slice(Number(offset)).startsWith(`${at + 1} 0 obj`)).toBe(
        true,
      );
    });
  });

  it('writes its text in the fonts’ encoding, escaped', () => {
    expect(file).toContain('(Lim-Dûl \\(1\\) \\\\ ? ’) Tj');
  });
});

it('wraps text at spaces, and breaks a word longer than a line', () => {
  expect(wrap('Add one mana of any colour.', 10)).toEqual([
    'Add one',
    'mana of',
    'any',
    'colour.',
  ]);
  expect(wrap('Abcdefghijkl', 5)).toEqual(['Abcde', 'fghij', 'kl']);
});

describe('a share and its 95 % interval', () => {
  it('matches the Wilson score interval worked by hand', () => {
    const half = share(core, 5, 10);
    expect(half.value).toBe(0.5);
    expect(half.low).toBeCloseTo(0.2366, 4);
    expect(half.high).toBeCloseTo(0.7634, 4);
  });

  it('stays inside 0 and 1', () => {
    expect(share(core, 0, 3).low).toBe(0);
    expect(share(core, 3, 3).high).toBe(1);
  });

  it('is not a number for a share of nothing', () => {
    expect(share(core, 0, 0).value).toBeNaN();
  });
});
