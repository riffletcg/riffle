<script lang="ts">
  import {page} from '$app/state';
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
  const classified = $derived(
    data.archetypes.reduce((sum, each) => sum + each.estimate.successes, 0),
  );
  const top = $derived(
    Math.max(0, ...data.archetypes.map(each => each.estimate.value)),
  );
  const percent = $derived(
    new Intl.NumberFormat(page.data.messages.locale, {
      style: 'percent',
      maximumFractionDigits: 1,
    }),
  );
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
            events: data.events.length,
            from: new Date(data.from),
            to: new Date(data.to),
            same: data.from === data.to ? 'yes' : 'no',
          })}
        {/if}
        {#if data.held > data.events.length}
          {t('metagame.capped', {held: data.held, read: data.events.length})}
        {/if}
      </p>
    </Toolbar>
  </form>

  <Stats
    stats={[
      {label: t('metagame.stat.events'), value: data.events.length},
      {label: t('metagame.stat.lists'), value: data.lists},
      {label: t('metagame.stat.classified'), value: classified},
      {label: t('event.archetypes'), value: data.archetypes.length},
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
                <th scope="row"><bdi>{archetype.label}</bdi></th>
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
                    <span>{percent.format(value)}</span>
                  </div>
                </td>
                <td class="number">
                  {t('chart.range', {
                    low: percent.format(low),
                    high: percent.format(high),
                  })}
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

  <Panel title={t('metagame.events')} id="events" flush>
    <Scrolling labelledby="events">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('event.date')}</th>
            <th scope="col">{t('metagame.event')}</th>
            <th scope="col" class="number">{t('event.players')}</th>
            <th scope="col" class="number">{t('chart.count')}</th>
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
              <td class="number">{event.lists}</td>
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

  .explain {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }
</style>
