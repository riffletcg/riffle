/** How the events pages read what the service gives a round at a time, and an event's plan from a form. */
import type {RoundTable} from '#lib/events.ts';
import type {Problem} from '#lib/problems.ts';
import {readTable} from '#lib/server/release.ts';
import {ask, type Caller} from '#lib/server/service.ts';
import {countedShare} from '#lib/statistics.ts';

/** A round as the service gives it: its tables, and what kept it from being paired by the game's rules. */
interface EventRound {
  tables: RoundTable[];
  problems: Problem[];
}

/** Every round of an event paired so far, the first first: the service reads one round at a time. */
export async function rounds(caller: Caller, path: string) {
  const paired: RoundTable[][] = [];
  for (;;) {
    const round = await ask<EventRound>(
      caller,
      `${path}/rounds/${paired.length + 1}`,
      {area: 'events'},
    );
    if ('problem' in round) {
      return paired;
    }
    paired.push(round.data.tables);
  }
}

/**
 * The plan a form gives for an event: its Swiss rounds and its top cut, each
 * left unsaid when its field is empty. The service checks the numbers.
 */
export function planOf(form: FormData) {
  const whole = (name: string) => {
    const value = String(form.get(name) ?? '').trim();
    return value ? Number(value) : null;
  };
  return {swiss_rounds: whole('rounds'), top_cut: whole('cut')};
}

/** The fewest matches a game's results must hold before its share of drawn matches is used. */
export const drawnFrom = 1000;

/**
 * The share of a game's matches that were drawn over the last 365 days, as
 * its metagame release counts them over every format and source; none when
 * the release holds fewer than `drawnFrom` matches, or no release is served.
 */
export async function drawnShare(game: string): Promise<number> {
  const found = await readTable('metagame', 'archetype_matchups');
  let matches = 0;
  let drawn = 0;
  for (const row of found?.rows ?? []) {
    if (row.game_id === game && Number(row.days) === 365) {
      const share = countedShare(row.archetype, row.opponent);
      const draws = Number(row.draws);
      matches += (Number(row.wins) + Number(row.losses) + draws) * share;
      drawn += draws * share;
    }
  }
  return matches >= drawnFrom ? drawn / matches : 0;
}
