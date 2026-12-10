import {describe, expect, it} from 'vitest';
import {readCsv} from '#lib/csv.ts';
import {
  againstOthers,
  byLowerEnd,
  byTier,
  expectedAsked,
  expectedOf,
  fieldCalls,
  matchupsOf,
  sharesOf,
  tierOf,
  winRate,
  type Matchups,
} from '#lib/statistics.ts';
import {versions} from '../fixtures/release.ts';
import {bucket, core} from './core.ts';

/** Reads the made-up metagame's matchups over its last 30 days, as the metagame page adds them up. */
function fixtureMatchups(): Matchups {
  const rows = readCsv(
    new TextDecoder().decode(
      bucket.get(`latest/metagame/${versions.metagame}/archetype_matchups.csv`),
    ),
  ).filter(row => row.days === '30');
  const counted: Matchups = {};
  for (const {archetype, opponent, wins, losses, draws} of rows) {
    (counted[archetype] ??= {})[opponent] = {
      wins: Number(wins),
      losses: Number(losses),
      draws: Number(draws),
    };
  }
  return counted;
}

describe('matchups', () => {
  it('gives a win rate without mirrors and draws, with its Wilson interval', () => {
    const counted = fixtureMatchups();
    expect(counted.Burn.Burn).toEqual({wins: 6, losses: 0, draws: 0});
    const overall = againstOthers('Burn', counted.Burn);
    expect(overall).toEqual({wins: 14, losses: 4, draws: 1});
    const rate = winRate(core, overall);
    expect(rate).toMatchObject({successes: 14, n: 18});
    expect(rate.value).toBeCloseTo(14 / 18);
    expect(rate.low).toBeGreaterThan(0.5);
    expect(rate.high).toBeLessThan(1);
  });
});

describe('a win rate expected against a field', () => {
  const counted = fixtureMatchups();
  const burn = (field: Record<string, number>) =>
    expectedOf(
      core.expected_win_rate(...expectedAsked('Burn', counted.Burn, field)),
    );

  it('weighs each matchup by its share of the field, the mirror at one half', () => {
    const estimate = burn({Burn: 5, Elves: 4, Control: 3});
    expect(estimate.value).toBeCloseTo(
      (5 * 0.5 + 4 * (7 / 10) + 3 * (7 / 8)) / 12,
    );
    expect(estimate.low).toBeLessThan(estimate.value);
    expect(estimate.high).toBeGreaterThan(estimate.value);
    expect(estimate).toMatchObject({n: 18, covered: 1});
  });

  it('leaves out an archetype never met, and says how much of the field is left', () => {
    const estimate = burn({Control: 1, Merfolk: 3});
    expect(estimate.value).toBeCloseTo(7 / 8);
    expect(estimate.covered).toBeCloseTo(0.25);
    expect(burn({Merfolk: 1}).value).toBeNaN();
    expect(burn({Burn: 1})).toMatchObject({value: 0.5, low: 0.5, high: 0.5});
  });

  it('weighs matches resampled once against each field as expected_win_rate does, and resamples other matches', async () => {
    const archetypes = Object.entries(counted).map(
      ([label, against]): [string, ReturnType<typeof matchupsOf>] => [
        label,
        matchupsOf(against),
      ],
    );
    const fields: Array<Record<string, number>> = [
      {Burn: 5, Elves: 4, Control: 3},
      {Control: 1, Merfolk: 3},
    ];
    for (const field of fields) {
      expect(await fieldCalls.weighField(archetypes, sharesOf(field))).toEqual(
        archetypes.map(([label]) =>
          core.expected_win_rate(
            ...expectedAsked(label, counted[label], field),
          ),
        ),
      );
    }
    const fewer = {Control: {wins: 1, losses: 1, draws: 0}};
    const field = {Burn: 1, Control: 1};
    expect(
      await fieldCalls.weighField(
        [['Burn', matchupsOf(fewer)]],
        sharesOf(field),
      ),
    ).toEqual([core.expected_win_rate(...expectedAsked('Burn', fewer, field))]);
  });

  it('ranks by the interval’s lower end', () => {
    const ranked = [
      {n: 2, value: 0.9, low: 0.3, high: 0.99},
      {n: 200, value: 0.6, low: 0.55, high: 0.65},
      {n: 0, value: NaN, low: NaN, high: NaN},
    ].sort(byLowerEnd);
    expect(ranked.map(each => each.n)).toEqual([200, 2, 0]);
  });
});

describe('tiers', () => {
  const at = (low: number, high: number, n = 100) => ({
    n,
    value: (low + high) / 2,
    low,
    high,
  });

  it.each([
    [0.53, 0.6, 1],
    [0.52, 0.6, 2],
    [0.51, 0.6, 2],
    [0.5, 0.6, 3],
    [0.45, 0.5, 3],
    [0.4, 0.49, 4],
  ] as const)('put an interval from %f to %f in tier %s', (low, high, tier) => {
    expect(tierOf(at(low, high))).toBe(tier);
  });

  it('rank nothing with too few matches or no interval', () => {
    expect(tierOf(at(0.6, 0.9, 19))).toBe('few');
    expect(tierOf(at(Number.NaN, Number.NaN))).toBe('few');
  });

  it('group the ranked archetypes by tier, keeping their order and leaving out empty tiers', () => {
    const ranked = [
      {label: 'a', estimate: at(0.55, 0.6)},
      {label: 'b', estimate: at(0.45, 0.55)},
      {label: 'c', estimate: at(0.6, 0.9, 5)},
      {label: 'd', estimate: at(0.44, 0.56)},
    ];
    expect(
      byTier(ranked).map(({tier, members}) => [
        tier,
        members.map(each => each.label),
      ]),
    ).toEqual([
      [1, ['a']],
      [3, ['b', 'd']],
      ['few', ['c']],
    ]);
  });
});
