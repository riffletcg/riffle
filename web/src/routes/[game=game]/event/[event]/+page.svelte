<script lang="ts">
  import {resolve} from '$app/paths';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import EstimateChart from '#lib/components/EstimateChart.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const total = $derived(
    data.archetypes.reduce((sum, bar) => sum + bar.estimate.successes, 0),
  );
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('event.description', {
    name: data.name,
    game: t(games[params.game].name),
  })}
/>

<p class="small">{t(games[params.game].name)}</p>
<h1><bdi>{data.name}</bdi></h1>
<dl>
  <dt>{t('event.format')}</dt>
  <dd>{data.format}</dd>
  <dt>{t('event.date')}</dt>
  <dd>{t('set.day', {day: new Date(data.date)})}</dd>
  <dt>{t('event.players')}</dt>
  <dd>{shown(data.players)}</dd>
</dl>

<h2>{t('event.archetypes')}</h2>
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
  <p>{t('event.noArchetypes')}</p>
{/if}

<h2 id="standings">{t('event.standings')}</h2>
<Scrolling labelledby="standings">
  <table>
    <thead>
      <tr>
        <th scope="col" class="number">{t('event.rank')}</th>
        <th scope="col">{t('event.archetype')}</th>
        <th scope="col">{t('event.record')}</th>
        <th scope="col">{t('event.list')}</th>
      </tr>
    </thead>
    <tbody>
      {#each data.lists as list (list.id)}
        <tr>
          <td class="number">{shown(list.rank)}</td>
          <td>{shown(list.archetype)}</td>
          <td>
            {t('event.wins', {
              wins: list.wins,
              losses: list.losses,
              draws: list.draws,
            })}
          </td>
          <td>
            <a
              href={resolve('/[game=game]/deck/[list]', {
                game: params.game,
                list: list.id,
              })}
            >
              {t('event.open', {rank: list.rank ?? 'none'})}
            </a>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</Scrolling>

<GameNotice game={params.game} releases={[data.release]} />
