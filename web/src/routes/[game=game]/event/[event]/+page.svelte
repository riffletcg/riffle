<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import EstimateChart from '#lib/components/EstimateChart.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import PlayerHandle from '#lib/components/PlayerHandle.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  // The players' column shows only where the service shows some player's handle.
  const handled = $derived(data.lists.some(list => list.handle));
  const total = $derived(
    data.archetypes.reduce((sum, bar) => sum + bar.estimate.successes, 0),
  );
  const stats = $derived([
    {
      label: t('event.date'),
      value: t('set.day', {day: new Date(data.date)}),
    },
    {label: t('event.players'), value: data.players ?? shown(undefined)},
    {label: t('event.lists'), value: data.lists.length},
    {label: t('event.archetypes'), value: data.archetypes.length},
  ]);
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('event.description', {
    name: data.name,
    game: t(games[params.game].name),
  })}
/>

<PageHeader eyebrow={t(games[params.game].name)} title={data.name}>
  <p class="format">
    <span class="visually-hidden">{t('event.format')}</span>
    <Badge tone="info"><bdi>{data.formatName}</bdi></Badge>
  </p>
</PageHeader>

<Stats {stats} />

<div class="columns">
  <Panel title={t('event.standings')} id="standings" flush>
    {#if data.lists.length}
      <Scrolling labelledby="standings">
        <table>
          <thead>
            <tr>
              <th scope="col" class="number">{t('event.rank')}</th>
              <th scope="col">{t('event.archetype')}</th>
              {#if handled}
                <th scope="col">{t('event.player')}</th>
              {/if}
              <th scope="col" class="number">{t('event.record')}</th>
              <th scope="col">{t('event.list')}</th>
            </tr>
          </thead>
          <tbody>
            {#each data.lists as list (list.id)}
              <tr>
                <td class="number rank">{shown(list.rank)}</td>
                <th scope="row" class:unknown={!list.archetype}>
                  {#if list.archetype}
                    <a
                      href={resolve(
                        '/[game=game]/archetype/[format]/[archetype]',
                        {
                          game: params.game,
                          format: encodeURIComponent(data.format),
                          archetype: encodeURIComponent(list.archetype),
                        },
                      )}
                    >
                      <bdi>{list.archetype}</bdi>
                    </a>
                  {:else}
                    {shown(list.archetype)}
                  {/if}
                </th>
                {#if handled}
                  <td>
                    {#if list.handle}
                      <PlayerHandle
                        handle={list.handle}
                        profile={list.profile}
                      />
                    {:else}
                      {t('event.noHandle')}
                    {/if}
                  </td>
                {/if}
                <td class="number">
                  {t('event.wins', {
                    wins: list.wins,
                    losses: list.losses,
                    draws: list.draws,
                  })}
                </td>
                <td>
                  <a
                    class="open"
                    href={resolve('/[game=game]/deck/[list]', {
                      game: params.game,
                      list: list.id,
                    })}
                  >
                    {t('event.open', {rank: list.rank ?? 'none'})}
                    <Icon name="arrow" size={16} />
                  </a>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
    {:else}
      <div class="inside">
        <EmptyState title={t('event.noLists')} icon="lists" />
      </div>
    {/if}
  </Panel>

  {#if data.archetypes.length}
    <EstimateChart
      id="archetypes"
      title={t('event.chart.title', {total})}
      description={t('event.chart.description')}
      column={t('event.archetype')}
      counted={t('chart.count')}
      bars={data.archetypes}
    />
  {:else}
    <EmptyState title={t('event.noArchetypes')} icon="chart" />
  {/if}
</div>

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .format {
    margin-block-end: 0;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 36rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .rank {
    inline-size: 4rem;
    font-weight: 650;
  }

  .unknown {
    color: var(--color-text-muted);
    font-weight: 400;
  }

  .open {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
    min-block-size: 1.5rem;
    white-space: nowrap;
  }

  .inside {
    padding: var(--space-2);
  }

  .inside > :global(*) {
    margin: 0;
  }
</style>
