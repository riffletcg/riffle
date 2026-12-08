import {describe, expect, it} from 'vitest';
import {
  askLoaded,
  calculators,
  draw,
  hand,
  mana,
  mulligans,
} from '../../src/routes/tools/calculators.ts';
import {core} from './core.ts';

const ask = askLoaded(core);
const asked = (query: Record<string, string>) => new URLSearchParams(query);

/** The number of ways to choose `k` of `n`, exactly. */
function choose(n: number, k: number): bigint {
  let ways = 1n;
  for (let step = 0n; step < BigInt(k); step++) {
    ways = (ways * (BigInt(n) - step)) / (step + 1n);
  }
  return ways;
}

/** A fraction in lowest terms, as the core writes one. */
function lowest(numerator: bigint, denominator: bigint) {
  let [a, b] = [numerator, denominator];
  while (b) {
    [a, b] = [b, a % b];
  }
  return {
    numerator: String(numerator / a),
    denominator: String(denominator / a),
  };
}

describe('the calculators', () => {
  it.each(Object.entries(calculators))(
    '%s reads back the form it writes',
    (_name, calculator: (typeof calculators)[keyof typeof calculators]) => {
      const first = calculator.read(asked({}));
      const again = calculator.read(asked(calculator.write(first as never)));
      expect(again).toEqual(first);
    },
  );

  it('answer a mana-base question as the core’s own test counts it', async () => {
    // Two red and one more from nine cards of sixty, with fourteen red sources and ten green:
    // seven cards in the opening hand and two draws by turn 3 for the player who goes first.
    const answer = await mana.work(
      ask,
      mana.read(
        asked({
          deck: '60',
          hand: '7',
          turn: '3',
          order: 'play',
          cost: '1RR',
          makes1: 'R',
          count1: '14',
          makes2: 'g',
          count2: '10',
        }),
      ),
    );
    let payable = 0n;
    for (let red = 2; red <= 9; red++) {
      for (let green = 0; green <= 9 - red; green++) {
        if (red + green >= 3) {
          payable +=
            choose(14, red) * choose(10, green) * choose(36, 9 - red - green);
        }
      }
    }
    expect(answer.at?.seen).toBe(9);
    expect(answer.at?.chance.castable).toMatchObject(
      lowest(payable, choose(60, 9)),
    );
    expect(answer.problems).toEqual([]);
    expect(answer.turns?.map(each => each.turn)).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
    ]);
  });

  it('answer a draw as the core’s own test counts it', async () => {
    const answer = await draw.work(
      ask,
      draw.read(asked({deck: '60', copies: '24', turn: '1', wanted: '3'})),
    );
    expect(answer.seen).toBe(7);
    expect(answer.odds.exactly).toMatchObject(
      lowest(2024n * 58905n, 386206920n),
    );
    expect(answer.table.chances).toHaveLength(8);
  });

  it('answer a mulligan table worked by hand', async () => {
    const answer = await mulligans.work(
      ask,
      mulligans.read(
        asked({
          deck: '4',
          hand: '2',
          wanted: '2',
          least: '1',
          most: '1',
          looks: '2',
          rule: 'same',
        }),
      ),
    );
    const [first, second] = answer.table.looks;
    expect(first.kept).toMatchObject({numerator: '2', denominator: '3'});
    expect(second.reached).toMatchObject({numerator: '1', denominator: '3'});
    expect(second.kept_by_now).toMatchObject({
      numerator: '8',
      denominator: '9',
    });
  });

  it('draw one card fewer each time under the rule that says so', async () => {
    const answer = await mulligans.work(
      ask,
      mulligans.read(asked({hand: '7', looks: '9', rule: 'fewer'})),
    );
    expect(answer.looks.map(look => look.cards)).toEqual([7, 6, 5, 4, 3, 2, 1]);
  });

  it('leave out a group of no cards, and a group with no most has none', () => {
    const read = hand.read(
      asked({size1: '24', least1: '2', most1: '', size2: '', least2: ''}),
    );
    expect(read.groups).toEqual([
      {size: 24, least: 2, most: undefined},
      {size: 0, least: 0, most: undefined},
      {size: 0, least: 0, most: undefined},
    ]);
  });

  it('give the core’s problem when what is asked cannot be', async () => {
    const answer = await draw.work(
      ask,
      draw.read(asked({deck: '60', copies: '4', turn: '1', wanted: '9'})),
    );
    expect(answer.problems.map(problem => problem.code)).toEqual([
      'math.out_of_range',
    ]);
  });

  it('read a number that is not whole as the first example', () => {
    expect(draw.read(asked({deck: '-3', copies: 'four'}))).toMatchObject({
      deck: 60,
      copies: 4,
    });
    expect(draw.read(asked({deck: '99999999999'})).deck).toBe(2 ** 32 - 1);
  });

  it('read a cost as the card writes it, through the core', async () => {
    const braces = await mana.work(ask, mana.read(asked({cost: '{1}{R}{R}'})));
    const short = await mana.work(ask, mana.read(asked({cost: '1RR'})));
    expect(braces.at?.chance).toEqual(short.at?.chance);

    const unread = await mana.work(ask, mana.read(asked({cost: '1R{Q}'})));
    expect(unread.at).toBeUndefined();
    expect(unread.problems).toMatchObject([
      {code: 'math.cost_unreadable', params: {symbol: '{Q}'}},
    ]);
  });
});
