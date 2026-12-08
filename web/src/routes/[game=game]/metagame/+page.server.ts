import {loadCore} from '#lib/server/core.ts';
import {expectedAsked, expectedOf, share} from '#lib/statistics.ts';
import type {PageServerLoadEvent} from './$types';
import {readField, spanOf} from './field.server.ts';

// A field share a reader set is sent as `field:<archetype>`, in percent.
const fieldParameter = 'field:';

/**
 * The archetypes played in one format over a span of time, with each one's
 * share of the lists and its best finish, the win rate each can expect
 * against the field as played or as a reader set it, and the events they
 * came from.
 */
export async function load(event: PageServerLoadEvent) {
  const asked = event.url.searchParams;
  const field = await readField(
    event,
    event.params.game,
    asked.get('format') || undefined,
    spanOf(asked),
  );

  const classified = [...field.archetypes.values()].reduce(
    (sum, each) => sum + each.lists,
    0,
  );
  const core = classified ? await loadCore() : undefined;
  const ranked = [...field.archetypes]
    .sort((a, b) => b[1].lists - a[1].lists || a[0].localeCompare(b[0]))
    .map(([label, {lists, best}]) => ({
      label,
      best,
      estimate: share(core!, lists, classified),
    }));

  // The field a reader set, in percent, or else the field as it was played.
  const set = ranked.map(({label}) =>
    Number(asked.get(fieldParameter + label)),
  );
  const chosen = set.every(Number.isFinite) && set.some(weight => weight > 0);
  const weights = ranked.map(({label, estimate}, at) => ({
    label,
    weight: chosen
      ? Math.max(0, set[at])
      : Math.round(estimate.value * 1000) / 10,
  }));
  const weighed = Object.fromEntries(
    weights.map(({label, weight}) => [label, weight]),
  );

  return {
    ...field,
    archetypes: ranked,
    field: weights,
    expected: ranked.map(({label}) =>
      expectedOf(
        core!.expected_win_rate(
          ...expectedAsked(label, field.matchups[label] ?? {}, weighed),
        ),
      ),
    ),
    // How the core's bootstrap resamples, which the chart's description names.
    bootstrap: core?.bootstrap(),
    fieldParameter,
  };
}
