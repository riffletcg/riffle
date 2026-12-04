/**
 * Shares with their uncertainty, by the convention Riffle's analyses use: a
 * Wilson score interval at the 95 % level, which stays inside 0 and 1 and
 * behaves for small samples where the normal approximation does not. The
 * shared core works it out, so the site and the analyses give the same bits.
 */
import type {Core} from './core.ts';

/** An estimate with its 95 % interval, from `n` games or lists; unknown values are not numbers. */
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
