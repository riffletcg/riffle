/**
 * Shares, win rates, and expected win rates with their uncertainty, by the
 * convention Riffle's analyses use. A share or a win rate carries a Wilson
 * score interval at the 95 % level, which stays inside 0 and 1 and behaves for
 * small samples where the normal approximation does not; the shared core
 * works it out, so the site and the analyses give the same bits. A quantity
 * derived from several rates, such as a win rate expected against a field,
 * carries a percentile bootstrap interval instead, from resampled matches,
 * which the core works out too.
 */
import type {
  ExpectedWinRate,
  FieldShare,
  Matchup,
  ResampledMatchups,
} from 'riffle-core';
import {loadCore, type Core} from './core.ts';

/** An estimate with its 95 % interval, from `n` games, matches, or lists; unknown values are not numbers. */
export interface Estimate {
  n: number;
  value: number;
  low: number;
  high: number;
  /** How many of the `n` counted, for a share. */
  successes?: number;
  /** The exact value, where one is known. */
  exact?: number;
}

export interface Share extends Estimate {
  successes: number;
}

/** Returns a share and its Wilson score interval; a share of nothing is not a number. */
export function share(core: Core, successes: number, n: number): Share {
  const p = core.wilson(successes, n);
  return {
    successes,
    n,
    value: p.value ?? NaN,
    low: p.interval_low ?? NaN,
    high: p.interval_high ?? NaN,
  };
}

/** One archetype's matches against another, counted from its own side. */
export interface Tally {
  wins: number;
  losses: number;
  draws: number;
}

/** The matches each archetype played against each archetype, its mirror included. */
export type Matchups = Record<string, Record<string, Tally>>;

/** Adds up an archetype's matches against every other archetype, leaving out its mirror. */
export function againstOthers(
  self: string,
  against: Record<string, Tally>,
): Tally {
  return Object.entries(against)
    .filter(([other]) => other !== self)
    .reduce(
      (sum, [, tally]) => ({
        wins: sum.wins + tally.wins,
        losses: sum.losses + tally.losses,
        draws: sum.draws + tally.draws,
      }),
      {wins: 0, losses: 0, draws: 0},
    );
}

/**
 * Returns a match win rate and its Wilson score interval. A drawn match is
 * neither won nor lost, so it is left out of the rate and counted apart.
 */
/**
 * How much one row of a matchup table counts toward the matches played: a
 * mirror counts each of its decided matches once, as a win, and any other
 * pairing counts each match twice, once from each side, so a row counts half.
 */
export const countedShare = (archetype: string, opponent: string) =>
  archetype === opponent ? 1 : 0.5;

export const winRate = (core: Core, {wins, losses}: Tally): Share =>
  share(core, wins, wins + losses);

/**
 * Below this many decided matches a matchup is marked as few. The convention
 * asks for a stated count; this one is a judgement, kept here to change.
 */
export const fewMatches = 20;

/** A win rate expected against a field, and how much of the field it rests on. */
export interface Expected extends Estimate {
  /** The share of the field whose matchup is known: the mirror, and every opponent met. */
  covered: number;
}

/** Returns an archetype's decided matches against each archetype it met, as the core takes them. */
export const matchupsOf = (against: Record<string, Tally>): Matchup[] =>
  Object.entries(against).map(([opponent, {wins, losses}]) => ({
    opponent,
    wins,
    losses,
  }));

/** Returns a field's weights as the core takes them. */
export const sharesOf = (field: Record<string, number>): FieldShare[] =>
  Object.entries(field).map(([archetype, weight]) => ({archetype, weight}));

/**
 * Returns what the core's `expected_win_rate` is asked for an archetype: its
 * decided matches against each archetype it met, and the field's weights.
 */
export const expectedAsked = (
  self: string,
  against: Record<string, Tally>,
  field: Record<string, number>,
): [string, Matchup[], FieldShare[]] => [
  self,
  matchupsOf(against),
  sharesOf(field),
];

// Each archetype's matches resampled once in the worker, with the matches
// they were resampled from, kept while a page weighs them against fields.
let kept: {asked: string; archetypes: ResampledMatchups[]} | undefined;

/**
 * Returns each archetype's expected win rate against a field, in the order the
 * archetypes are given. The matches are resampled once and kept, so moving a
 * weight only weighs them again; other matches replace them.
 */
async function weighField(
  archetypes: Array<[string, Matchup[]]>,
  field: FieldShare[],
): Promise<ExpectedWinRate[]> {
  const asked = JSON.stringify(archetypes);
  if (kept?.asked !== asked) {
    const core = await loadCore();
    kept?.archetypes.forEach(each => each.free());
    kept = {
      asked,
      archetypes: archetypes.map(
        ([label, matchups]) => new core.ResampledMatchups(label, matchups),
      ),
    };
  }
  return kept.archetypes.map(each => each.expected_win_rate(field));
}

/** The calls the core's worker answers over matches it keeps resampled. */
export const fieldCalls = {weighField};

/** Returns the core's expected win rate as an estimate; one the core could not give is not a number. */
export const expectedOf = (rate: ExpectedWinRate): Expected => ({
  n: rate.n,
  value: rate.value ?? NaN,
  low: rate.interval_low ?? NaN,
  high: rate.interval_high ?? NaN,
  covered: rate.covered,
});

/** Orders estimates by their interval's lower end, highest first, as the convention ranks them. */
export const byLowerEnd = (a: Estimate, b: Estimate) =>
  (Number.isNaN(b.low) ? -1 : b.low) - (Number.isNaN(a.low) ? -1 : a.low) ||
  b.value - a.value;

/**
 * The lines tiers are drawn at, on a win rate's 95 % interval. Tier 1 is
 * Vicious Syndicate's published line, a lower end above 52 %; HSReplay draws
 * its tiers by distance from 50 %. Neither publishes a formula, so the lines
 * are a judgement kept here.
 */
export const tierLines = {first: 0.52, even: 0.5};

/** A named tier, from 1, the strongest, to 4; `few` for too few matches to rank. */
export type Tier = 1 | 2 | 3 | 4 | 'few';

/**
 * Returns an estimate's tier: 1 when its interval's lower end is above 52 %,
 * 2 when it is above 50 %, 3 when the interval holds 50 %, and 4 when its
 * upper end is below 50 %. Fewer than `fewMatches` matches, or no interval,
 * is too few to rank.
 */
export function tierOf({n, low, high}: Estimate): Tier {
  if (n < fewMatches || Number.isNaN(low) || Number.isNaN(high)) {
    return 'few';
  }
  if (low > tierLines.first) {
    return 1;
  }
  if (low > tierLines.even) {
    return 2;
  }
  return high < tierLines.even ? 4 : 3;
}

const tierOrder: Tier[] = [1, 2, 3, 4, 'few'];

/** Groups ranked estimates by tier, strongest tier first, keeping their order within each; empty tiers are left out. */
export function byTier<T extends {estimate: Estimate}>(
  ranked: T[],
): Array<{tier: Tier; members: T[]}> {
  return tierOrder
    .map(tier => ({
      tier,
      members: ranked.filter(each => tierOf(each.estimate) === tier),
    }))
    .filter(({members}) => members.length);
}
