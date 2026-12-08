<!-- The playtest page's experiments: what to run, the run in its own worker, and its estimates as charts and tables. -->
<script lang="ts">
  import {onMount} from 'svelte';
  import EstimateChart, {type Bar} from '#lib/components/EstimateChart.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import type {ListData} from '#lib/catalog.ts';
  import {download} from '#lib/download.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {
    countsLands,
    definition,
    runInputs,
    seatPolicies,
    searches,
  } from '#lib/playtest/definition.ts';
  import {grouped, refusalOf} from '#lib/playtest/results.ts';
  import {
    given,
    type Coverage,
    type Estimate,
    type Experiment,
    type Group,
    type Played,
    type Ran,
    type Releases,
    type Versions,
  } from '#lib/playtest/types.ts';
  import {startEngine, type Engine} from '#lib/playtest/worker.ts';
  import type {Problem} from '#lib/problems.ts';
  import type {Estimate as Interval} from '#lib/statistics.ts';
  import {t} from '#lib/words.ts';
  import {newSeed, seedLimit} from './seeds.ts';

  interface Props {
    game: Played;
    list: string;
    opponent: string;
    /** What the engine can play of each list, once it has said. */
    mine?: Coverage;
    theirs?: Coverage;
    releases?: Releases;
    search?: ListData;
    versions?: Versions;
    /** Whether the engine and the releases are read. */
    ready: boolean;
    /** The catalog's items a list's lines name. */
    itemsOf: (text: string) => Promise<string[]>;
    /** A card's name, by its item. */
    nameOf: (item: string) => string;
  }

  const {
    game,
    list,
    opponent,
    mine,
    theirs,
    releases,
    search,
    versions,
    ready,
    itemsOf,
    nameOf,
  }: Props = $props();

  let kind = $state<'goldfish' | 'matchup'>('goldfish');
  let games = $state(1000);
  let seed = $state(0);
  let turns = $state(10);
  let damage = $state(20);
  let lands = $state(4);
  let cast = $state('');
  const pilots = $state<[string, string]>(['random', 'random']);
  const playouts = $state<[number, number]>([8, 8]);
  let partial = $state(false);
  let running = $state<number>();
  let stopped = $state(false);
  let ran = $state<Ran>();
  let refused = $state<Problem>();
  // The engine that runs an experiment, which is stopped to stop it.
  let runner: Engine | undefined;

  onMount(() => {
    seed = newSeed();
    return () => runner?.stop();
  });

  const lowest = $derived(
    [mine, ...(kind === 'matchup' ? [theirs] : [])].some(
      coverage => coverage?.lowest !== 'tested',
    ),
  );
  const runnable = $derived(
    Boolean(
      ready && mine?.playable && (kind === 'goldfish' || theirs?.playable),
    ),
  );
  // Why the experiment cannot run yet, said beside the button.
  const reason = $derived<MessageKey | undefined>(
    !ready
      ? undefined
      : !runnable
        ? 'playtest.needsPlayable'
        : lowest && !partial
          ? 'playtest.needsTested'
          : undefined,
  );
  const castable = $derived(
    [
      ...new Set(
        (mine?.cards ?? []).flatMap(card =>
          card.section === 'main' && card.status ? [card.name] : [],
        ),
      ),
    ].sort(),
  );

  async function runExperiment(event: SubmitEvent) {
    event.preventDefault();
    const pilot = (at: 0 | 1) => ({
      name: pilots[at],
      version:
        versions!.policies.find(policy => policy.name === pilots[at])
          ?.version ?? '1',
      playouts: playouts[at],
    });
    const shared = {game, games, seed, turns, partial};
    const experiment: Experiment =
      kind === 'goldfish'
        ? {
            ...shared,
            kind,
            damage,
            ...(countsLands(game) ? {lands} : {}),
            ...(cast ? {cast} : {}),
          }
        : {
            ...shared,
            kind,
            pilots: [pilot(0), pilot(1)],
          };
    const inputs = runInputs(
      game,
      releases!,
      search!,
      [
        ...(await itemsOf(list)),
        ...(kind === 'matchup' ? await itemsOf(opponent) : []),
      ],
      list,
      kind === 'matchup' ? opponent : undefined,
    );
    ran = refused = undefined;
    stopped = false;
    running = games;
    runner = startEngine();
    const answer = await runner.ask(
      'run',
      definition(experiment, releases!.catalog),
      inputs,
    );
    runner.stop();
    runner = running = undefined;
    if (given(answer, 'estimates')) {
      ran = answer;
    } else {
      refused = refusalOf(answer.problems[0], nameOf, game);
    }
  }

  function stop() {
    runner?.stop();
    runner = running = undefined;
    stopped = true;
  }

  /** Words a run's subject, such as `damage>=20` or `cast:Lightning Bolt`. */
  function outcome(subject: string): string {
    const [, what, amount] = /^(damage|lands)>=(\d+)$/.exec(subject) ?? [];
    if (what === 'damage') {
      return t('playtest.outcome.damage', {amount: Number(amount)});
    }
    if (what === 'lands') {
      return t('playtest.outcome.lands', {count: Number(amount)});
    }
    return subject.startsWith('cast:')
      ? t('playtest.outcome.cast', {card: subject.slice('cast:'.length)})
      : subject;
  }

  const won: Record<string, MessageKey> = {
    list: 'playtest.won.list',
    opponent: 'playtest.won.opponent',
    either: 'playtest.won.either',
  };

  /** An estimate as a chart draws it, with what is unknown as no number. */
  function interval(estimate: Estimate): Interval {
    return {
      n: estimate.n,
      value: estimate.value ?? NaN,
      low: estimate.interval_low ?? NaN,
      high: estimate.interval_high ?? NaN,
      ...(estimate.successes === null ? {} : {successes: estimate.successes}),
      ...(estimate.exact_value === null ? {} : {exact: estimate.exact_value}),
    };
  }

  /** What one chart of a run shows: its words, and a bar for each estimate. */
  function chart(group: Group): {
    title: string;
    description: string;
    bars: Bar[];
  } {
    const bars = (label: (estimate: Estimate) => string) =>
      group.estimates.map(estimate => ({
        label: label(estimate),
        estimate: interval(estimate),
      }));
    switch (group.statistic) {
      case 'won':
        return {
          title: t('playtest.chart.won.title'),
          description: t('playtest.chart.won.description'),
          bars: bars(estimate =>
            estimate.statistic === 'drawn'
              ? t(won.either)
              : t(won[estimate.subject] ?? won.either),
          ),
        };
      case 'mean_turns':
        return {
          title: t('playtest.chart.turns.title'),
          description: t('playtest.chart.turns.description'),
          bars: bars(() => t('playtest.everyGame')),
        };
      case 'outcome_by_turn':
        return {
          title: t('playtest.chart.byTurn.title', {
            outcome: outcome(group.subject),
          }),
          description: t('playtest.chart.byTurn.description'),
          bars: bars(estimate =>
            t('playtest.turn', {turn: estimate.turn ?? 0}),
          ),
        };
      case 'outcome_mean_turn':
        return {
          title: t('playtest.chart.firstTurn.title'),
          description: t('playtest.chart.firstTurn.description'),
          bars: bars(estimate => outcome(estimate.subject)),
        };
      case 'kept_by_look':
        return {
          title: t('playtest.chart.kept.title'),
          description: t('playtest.chart.kept.description'),
          bars: bars(estimate =>
            t('playtest.look', {look: estimate.turn ?? 0}),
          ),
        };
      default:
        return {
          title: t('playtest.chart.other.title', {statistic: group.statistic}),
          description: t('playtest.chart.other.description'),
          bars: bars(estimate =>
            `${estimate.subject} ${estimate.turn ?? ''}`.trim(),
          ),
        };
    }
  }
</script>

<Panel title={t('playtest.experiments')}>
  <p class="small">{t('playtest.experimentsExplain')}</p>
  <form class="settings" onsubmit={runExperiment}>
    <fieldset class="whole">
      <legend>{t('playtest.kind')}</legend>
      <label>
        <input type="radio" value="goldfish" bind:group={kind} />
        {t('playtest.kind.goldfish')}
      </label>
      <label>
        <input type="radio" value="matchup" bind:group={kind} />
        {t('playtest.kind.matchup')}
      </label>
    </fieldset>
    <div>
      <label for="games">{t('playtest.games')}</label>
      <input id="games" type="number" min="1" max="100000" bind:value={games} />
    </div>
    <div>
      <label for="seed">{t('playtest.seed')}</label>
      <input
        id="seed"
        type="number"
        min="0"
        max={seedLimit - 1}
        bind:value={seed}
      />
    </div>
    <div>
      <label for="turns">{t('playtest.turns')}</label>
      <input id="turns" type="number" min="1" max="100" bind:value={turns} />
    </div>
    {#if kind === 'goldfish'}
      <div>
        <label for="damage">{t('playtest.damage')}</label>
        <input id="damage" type="number" min="1" bind:value={damage} />
      </div>
      {#if countsLands(game)}
        <div>
          <label for="lands">{t('playtest.lands')}</label>
          <input id="lands" type="number" min="1" bind:value={lands} />
        </div>
      {/if}
      <div>
        <label for="cast">{t('playtest.cast')}</label>
        <select id="cast" bind:value={cast}>
          <option value="">{t('playtest.noCard')}</option>
          {#each castable as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      </div>
    {:else}
      {#each [t('playtest.list'), t('playtest.opponent')] as named, at (at)}
        <div>
          <label for="pilot-{at}">{t('playtest.pilot', {list: named})}</label>
          <select id="pilot-{at}" bind:value={pilots[at]}>
            {#each seatPolicies as policy (policy)}
              <option value={policy}>
                {t('playtest.pilot.policy', {policy})}
              </option>
            {/each}
          </select>
        </div>
        {#if searches(pilots[at])}
          <div>
            <label for="playouts-{at}">
              {t('playtest.playouts', {list: named})}
            </label>
            <input
              id="playouts-{at}"
              type="number"
              min="1"
              max="256"
              bind:value={playouts[at]}
            />
          </div>
        {/if}
      {/each}
    {/if}
    <label class="whole">
      <input type="checkbox" bind:checked={partial} />
      {t('playtest.partial')}
    </label>
    <div class="whole">
      {#if running === undefined}
        <button
          disabled={!ready || reason !== undefined}
          aria-describedby={reason ? 'run-reason' : undefined}
        >
          {t('playtest.run')}
        </button>
      {:else}
        <button type="button" onclick={stop}>{t('playtest.cancel')}</button>
      {/if}
      {#if reason}
        <p id="run-reason" class="small">{t(reason)}</p>
      {/if}
    </div>
  </form>

  <p role="status" class="ran">
    {#if running !== undefined}
      {t('playtest.running', {games: running})}
    {:else if stopped}
      {t('playtest.stopped')}
    {:else if ran}
      {t('playtest.ran', {games: ran.experiment.definition.games})}
      {ran.experiment.exact_checks.passed
        ? t('playtest.exact.passed', {
            checked: ran.experiment.exact_checks.checked,
          })
        : t('playtest.exact.failed', {
            checked: ran.experiment.exact_checks.checked,
            outside: ran.experiment.exact_checks.outside,
          })}
    {/if}
  </p>
  {#if refused}
    <Refusal problem={refused} />
  {/if}
  {#if ran}
    <div class="results-head">
      <h3>{t('playtest.results')}</h3>
      <button
        type="button"
        class="quiet"
        aria-describedby="experiment-help"
        onclick={() =>
          download(
            JSON.stringify(ran!.experiment, null, 2) + '\n',
            'experiment.json',
            'application/json',
          )}
      >
        {t('playtest.downloadExperiment')}
      </button>
    </div>
    <p id="experiment-help" class="small">{t('playtest.experimentHelp')}</p>
    {#if ran.experiment.coverage.items_below.length}
      <p>
        {t('playtest.below', {
          count: ran.experiment.coverage.items_below.length,
          cards: ran.experiment.coverage.items_below
            .map(item => nameOf(item.item_id))
            .join(', '),
        })}
      </p>
    {/if}
    <div class="charts">
      {#each grouped(ran.estimates) as group, at (at)}
        {@const shown = chart(group)}
        <EstimateChart
          id="estimates-{at}"
          title={shown.title}
          description={shown.description}
          column={t('playtest.results')}
          counted={t('playtest.games')}
          bars={shown.bars}
          share={group.share}
        />
      {/each}
    </div>
  {/if}
</Panel>

<style>
  .ran:not(:empty) {
    margin-block-start: var(--space-2);
    font-weight: 600;
  }

  .results-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-2);
    margin-block-start: var(--space-3);
  }

  .results-head h3 {
    margin: 0;
  }

  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 30rem), 1fr));
    align-items: start;
    gap: 0 var(--space-3);
  }
</style>
