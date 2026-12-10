/** How the playtest page reads what the engine answered: its refusals, and a run's estimates. */
import type {Problem} from '../problems.ts';
import {engine, type Estimate, type Group, type Played} from './types.ts';

const isProblem = (value: unknown): value is Problem =>
  typeof (value as Partial<Problem> | null)?.code === 'string';

/**
 * The problem the page shows for one the engine gave. A refused run,
 * definition, or coverage carries the problem that refused it as its
 * `reason`, which may carry its own, and the innermost is shown in its place:
 * its items named as cards, the releases it names by their versions, the
 * players by name and version, and a list of values by how many it holds.
 * A list that names commanders the game does not allow is told the most it
 * may name, as the engine describes the game.
 */
export function refusalOf(
  problem: Problem,
  nameOf: (item: string) => string,
  game: Played,
): Problem {
  const reason = problem.params.reason;
  if (isProblem(reason)) {
    return refusalOf(
      {code: reason.code, params: reason.params ?? {}},
      nameOf,
      game,
    );
  }
  const said = (value: unknown): string | number => {
    if (typeof value === 'string' || typeof value === 'number') {
      return value;
    }
    if (typeof value === 'boolean') {
      return String(value);
    }
    if (Array.isArray(value)) {
      return value.map(said).join(', ');
    }
    const fields = (value ?? {}) as Record<string, unknown>;
    if (typeof fields.item_id === 'string') {
      return nameOf(fields.item_id);
    }
    return [fields.name, fields.version].filter(Boolean).join(' ');
  };
  const params: Record<string, unknown> = Object.fromEntries(
    Object.entries(problem.params).map(([name, value]) => [
      name,
      name === 'item_id' && typeof value === 'string'
        ? nameOf(value)
        : said(value),
    ]),
  );
  for (const [name, value] of Object.entries(problem.params)) {
    if (Array.isArray(value)) {
      params[name === 'items' ? 'count' : `${name}_count`] = value.length;
    }
  }
  if (problem.code === 'run.commanders_invalid') {
    const sections = engine.played[game]?.sections ?? [];
    params.most =
      sections.find(section => section.role === 'commander')?.most ?? 1;
  }
  return {code: problem.code, params};
}

/** Groups a run's estimates by statistic and subject, in the order the run gave them. */
export function grouped(estimates: Estimate[]): Group[] {
  const groups = new Map<string, Group>();
  for (const estimate of estimates) {
    // A mean of turns in a goldfish run is one chart across every outcome.
    const mean = estimate.method !== 'wilson';
    const key = mean
      ? estimate.statistic
      : `${estimate.statistic}\t${estimate.subject}`;
    if (!groups.has(key)) {
      groups.set(key, {
        statistic: estimate.statistic,
        subject: mean ? '' : estimate.subject,
        share: !mean,
        estimates: [],
      });
    }
    groups.get(key)!.estimates.push(estimate);
  }
  // A matchup's shares are one chart: each deck's wins and the draws.
  const won = [...groups.values()].filter(
    group => group.statistic === 'won' || group.statistic === 'drawn',
  );
  const rest = [...groups.values()].filter(group => !won.includes(group));
  return won.length
    ? [
        {
          statistic: 'won',
          subject: '',
          share: true,
          estimates: won.flatMap(group => group.estimates),
        },
        ...rest,
      ]
    : rest;
}
