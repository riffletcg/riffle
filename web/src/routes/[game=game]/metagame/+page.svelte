<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import EstimateChart from '#lib/components/EstimateChart.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {askWorker, workers} from '#lib/core.ts';
  import {games} from '#lib/games.ts';
  import {
    byLowerEnd,
    byTier,
    expectedOf,
    fewMatches,
    matchupsOf,
    sharesOf,
  } from '#lib/statistics.ts';
  import {latest} from '#lib/worker.ts';
  import {number, percent, shown, t} from '#lib/words.ts';
  import type {Matchup} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
  const classified = $derived(
    data.archetypes.reduce((sum, each) => sum + each.estimate.successes, 0),
  );
  const top = $derived(
    Math.max(0, ...data.archetypes.map(each => each.estimate.value)),
  );

  let weights = $derived(data.field.map(each => each.weight));
  const total = $derived(weights.reduce((sum, weight) => sum + weight, 0));

  // The server worked out the rates for the field it was sent; as a reader
  // moves the field, the core's worker weighs each archetype's matches,
  // resampled once, against it again.
  let rates = $derived(data.expected);
  const askRates = latest((field: Record<string, number>) =>
    askWorker(
      'weighField',
      data.archetypes.map(({label}): [string, Matchup[]] => [
        label,
        matchupsOf(data.matchups[label] ?? {}),
      ]),
      sharesOf(field),
    ),
  );
  async function weigh() {
    const answered = await askRates(
      Object.fromEntries(data.field.map(({label}, at) => [label, weights[at]])),
    );
    if (answered) {
      rates = answered.map(expectedOf);
    }
  }
  const sorted = $derived(
    data.archetypes
      .map(({label}, at) => ({label, estimate: rates[at]}))
      .sort(
        (a, b) =>
          byLowerEnd(a.estimate, b.estimate) || a.label.localeCompare(b.label),
      ),
  );
  const tiers = $derived(byTier(sorted));
  const ranked = $derived(
    sorted.map(({label, estimate}) => ({
      label: estimate.n < fewMatches ? t('chart.few', {label}) : label,
      estimate,
      note: percent(estimate.covered),
    })),
  );

  // This page with no field set, so the field is the one played.
  const asPlayed = $derived(
    `${resolve('/[game=game]/metagame', {game: params.game})}?format=${encodeURIComponent(data.format!)}&days=${data.days}#field`,
  );
  const archetypeHref = (label: string) =>
    `${resolve('/[game=game]/archetype/[format]/[archetype]', {
      game: params.game,
      format: encodeURIComponent(data.format!),
      archetype: encodeURIComponent(label),
    })}?days=${data.days}`;
</script>

<Head
  title={t('layout.title', {page: t('metagame.title', {game: name})})}
  description={t('metagame.description', {game: name})}
/>

<PageHeader
  eyebrow={name}
  title={t('metagame.title', {game: name})}
  subtitle={t('metagame.intro')}
/>

{#if !data.formats.length}
  <EmptyState title={t('metagame.noEvents')} icon="chart">
    <p>{t('metagame.noEventsText', {game: name})}</p>
  </EmptyState>
{:else}
  <form method="get">
    <Toolbar>
      <div>
        <label for="format">{t('event.format')}</label>
        <select id="format" name="format">
          {#each data.formats as format (format.id)}
            <option value={format.id} selected={format.id === data.format}>
              {format.name}
            </option>
          {/each}
        </select>
      </div>
      <div>
        <label for="days">{t('metagame.window')}</label>
        <select id="days" name="days">
          {#each data.windows as days (days)}
            <option value={days} selected={days === data.days}>
              {t('metagame.days', {days})}
            </option>
          {/each}
        </select>
      </div>
      <div>
        <button>{t('metagame.show')}</button>
      </div>
      <p class="small span grow">
        {#if data.from && data.to}
          {t('metagame.span', {
            events: data.held,
            from: new Date(data.from),
            to: new Date(data.to),
            same: data.from === data.to ? 'yes' : 'no',
          })}
        {/if}
      </p>
    </Toolbar>
  </form>

  <Stats
    stats={[
      {label: t('metagame.stat.events'), value: data.held},
      {label: t('metagame.stat.lists'), value: classified},
      {label: t('event.archetypes'), value: data.archetypes.length},
      {label: t('metagame.stat.matches'), value: data.matches},
    ]}
  />

  <Panel title={t('event.archetypes')} id="archetypes" flush>
    {#if data.archetypes.length}
      <Scrolling labelledby="archetypes">
        <table>
          <thead>
            <tr>
              <th scope="col" class="number">{t('event.rank')}</th>
              <th scope="col">{t('event.archetype')}</th>
              <th scope="col" class="number">{t('chart.count')}</th>
              <th scope="col">{t('chart.share')}</th>
              <th scope="col" class="number">{t('chart.interval')}</th>
              <th scope="col">{t('metagame.best')}</th>
            </tr>
          </thead>
          <tbody>
            {#each data.archetypes as archetype, at (archetype.label)}
              {@const {value, low, high, successes} = archetype.estimate}
              <tr>
                <td class="number">{at + 1}</td>
                <th scope="row">
                  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where it is made, with the span as its query -->
                  <a href={archetypeHref(archetype.label)}>
                    <bdi>{archetype.label}</bdi>
                  </a>
                </th>
                <td class="number">{successes}</td>
                <td>
                  <div class="share">
                    <!-- Drawn as a picture so the page's policy, which forbids inline styles, allows its length. -->
                    <svg
                      viewBox="0 0 100 1"
                      preserveAspectRatio="none"
                      aria-hidden="true"
                    >
                      <rect width={top ? (value / top) * 100 : 0} height="1" />
                    </svg>
                    <span>{percent(value)}</span>
                  </div>
                </td>
                <td class="number">
                  {t('chart.range', {low: percent(low), high: percent(high)})}
                </td>
                <td>
                  <a
                    href={resolve('/[game=game]/deck/[list]', {
                      game: params.game,
                      list: archetype.best.list,
                    })}
                  >
                    {t('metagame.finish', {
                      rank: archetype.best.rank ?? 'none',
                      wins: archetype.best.wins,
                    })}<span class="visually-hidden">
                      {t('metagame.finishOf', {archetype: archetype.label})}
                    </span>
                  </a>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
      <p class="small explain">{t('metagame.explain')}</p>
    {:else}
      <EmptyState title={t('event.noArchetypes')} icon="chart" />
    {/if}
  </Panel>

  {#if data.archetypes.length}
    <Panel title={t('metagame.field.title')} id="field">
      {#if data.matches}
        <p class="small">{t('metagame.field.intro')}</p>
        <form method="get" class="field">
          <input type="hidden" name="format" value={data.format} />
          <input type="hidden" name="days" value={data.days} />
          <fieldset>
            <legend>{t('metagame.field.shares')}</legend>
            <div class="weights">
              {#each data.field as { label }, at (label)}
                <div>
                  <label for="field-{at}"><bdi>{label}</bdi></label>
                  <input
                    id="field-{at}"
                    name={data.fieldParameter + label}
                    type="number"
                    inputmode="decimal"
                    min="0"
                    max="100"
                    step="0.1"
                    value={weights[at]}
                    oninput={({currentTarget}) => {
                      // A number half typed, such as `1.`, keeps the share as it was.
                      if (!currentTarget.validity.badInput) {
                        const weight = currentTarget.valueAsNumber;
                        weights = weights.with(
                          at,
                          Number.isFinite(weight) ? Math.max(0, weight) : 0,
                        );
                        if (workers) {
                          void weigh();
                        }
                      }
                    }}
                  />
                </div>
              {/each}
            </div>
          </fieldset>
          <p class="small">
            {t('metagame.field.total', {total: number(total)})}
          </p>
          <div class="actions">
            <button>{t('metagame.field.work')}</button>
            <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where it is made, with the format and span as its query -->
            <a href={asPlayed}>{t('metagame.field.played')}</a>
          </div>
        </form>
        <EstimateChart
          id="expected"
          title={t('metagame.field.chart.title')}
          description={t('metagame.field.chart.description', {
            replicates: data.bootstrap!.replicates,
            seed: data.bootstrap!.seed,
            few: fewMatches,
          })}
          column={t('event.archetype')}
          counted={t('metagame.stat.matches')}
          measure={t('metagame.field.expected')}
          notes={t('metagame.field.covered')}
          bars={ranked}
        />
        <h3 id="tiers">{t('metagame.tiers.title')}</h3>
        <dl class="tiers">
          {#each tiers as { tier, members } (tier)}
            <dt>{t('metagame.tier', {tier: String(tier)})}</dt>
            <dd>
              <ol>
                {#each members as { label } (label)}
                  <li>
                    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where it is made, with the span as its query -->
                    <a href={archetypeHref(label)}><bdi>{label}</bdi></a>
                  </li>
                {/each}
              </ol>
            </dd>
          {/each}
        </dl>
        <p class="small">
          {t('metagame.tiers.explain', {few: fewMatches})}
          {#if params.game === 'mtg'}
            {t('metagame.mtgo')}
          {/if}
        </p>
      {:else}
        <p class="small">{t('metagame.field.none')}</p>
      {/if}
    </Panel>
  {/if}

  <Panel title={t('metagame.events')} id="events" flush>
    {#if data.held > data.events.length}
      <p class="small explain">
        {t('metagame.capped', {held: data.held, read: data.events.length})}
      </p>
    {/if}
    <Scrolling labelledby="events">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('event.date')}</th>
            <th scope="col">{t('metagame.event')}</th>
            <th scope="col" class="number">{t('event.players')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.events as event (event.id)}
            <tr>
              <td class="date">{t('set.day', {day: new Date(event.date)})}</td>
              <th scope="row">
                <a
                  href={resolve('/[game=game]/event/[event]', {
                    game: params.game,
                    event: event.id,
                  })}
                >
                  <bdi>{event.name}</bdi>
                </a>
              </th>
              <td class="number">{shown(event.players)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .span {
    align-self: center;
    margin: 0;
  }

  .share {
    display: flex;
    align-items: center;
    gap: var(--space-1-5);
    min-inline-size: 12rem;
    font-variant-numeric: tabular-nums;
  }

  /* A set width, since a picture this wide and flat would otherwise ask for a very wide column. */
  .share svg {
    flex: 1 1 auto;
    inline-size: 10rem;
    block-size: 0.625rem;
    border-radius: var(--radius-pill);
    background: var(--color-sunken);
  }

  .share rect {
    fill: var(--chart-1);
  }

  .share span {
    min-inline-size: 3.5rem;
    font-weight: 600;
    text-align: end;
  }

  .date {
    white-space: nowrap;
  }

  /* Each tier's name beside its archetypes, strongest first, which run on as a line. */
  .tiers {
    display: grid;
    grid-template-columns: fit-content(12rem) minmax(0, 1fr);
    gap: var(--space-1) var(--space-3);
    overflow-wrap: anywhere;
    margin-block: var(--space-1-5);
  }

  .tiers dt {
    font-weight: 600;
  }

  .tiers dd,
  .tiers ol {
    margin: 0;
  }

  .tiers ol {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-0-5) var(--space-2);
    padding: 0;
    list-style: none;
  }

  .weights {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: var(--space-1-5) var(--space-2);
  }

  .weights input {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1-5) var(--space-2);
    margin-block-end: var(--space-3);
  }

  .explain {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }
</style>
