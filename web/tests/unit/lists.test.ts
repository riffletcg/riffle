import {describe, expect, it} from 'vitest';
import {compare, curve, recount} from '#lib/lists.ts';
import {share} from '#lib/statistics.ts';
import {core, fixtureSearch} from './core.ts';

const text = '1 Sol Ring\n4 Lightning Bolt\n\n2 Goblin Guide';
const parsed = (list: string) => core.parse_list('mtg', list);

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

it('counts a list’s cards by mana value', async () => {
  const data = await fixtureSearch('mtg');
  const resolved = core.resolve_list(
    parsed(text),
    data.listNames,
    data.listProducts,
    data.release,
  );
  expect(curve(resolved.entries, data.itemRows, 'mana_value')).toEqual([
    {value: 1, count: 7},
  ]);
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
