<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import PlayerHandle from '#lib/components/PlayerHandle.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {games} from '#lib/games.ts';
  import {percent, shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const game = $derived(t(games[params.game].name));
</script>

<Head
  title={t('layout.title', {page: t('player.title')})}
  description={t('player.description', {game})}
/>

<PageHeader
  eyebrow={game}
  title={t('player.title')}
  subtitle={t('player.intro')}
>
  <p class="pseudonym">
    {t('player.pseudonym', {pseudonym: data.pseudonym})}
  </p>
  {#if data.handle}
    <p class="pseudonym">
      {t('player.handle')}
      <PlayerHandle handle={data.handle} profile={data.profile} />
    </p>
  {/if}
</PageHeader>

<Stats
  stats={[
    {label: t('player.stat.lists'), value: data.lists.length},
    {label: t('player.stat.events'), value: data.events},
    {
      label: t('player.stat.record'),
      value: t('event.wins', data.record),
    },
    {
      label: t('player.stat.winRate'),
      value: percent(data.estimate.value),
      note: Number.isFinite(data.estimate.low)
        ? t('player.winRateNote', {
            n: data.estimate.n,
            low: percent(data.estimate.low),
            high: percent(data.estimate.high),
          })
        : undefined,
    },
  ]}
/>

<Panel title={t('player.lists')} id="lists" flush>
  {#if data.lists.length}
    <Scrolling labelledby="lists">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('event.date')}</th>
            <th scope="col">{t('metagame.event')}</th>
            <th scope="col">{t('event.format')}</th>
            <th scope="col" class="number">{t('event.rank')}</th>
            <th scope="col" class="number">{t('event.record')}</th>
            <th scope="col">{t('event.list')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.lists as list (list.id)}
            <tr>
              <td class="date">
                {list.date
                  ? t('set.day', {day: new Date(list.date)})
                  : shown(undefined)}
              </td>
              <th scope="row">
                <a
                  href={resolve('/[game=game]/event/[event]', {
                    game: params.game,
                    event: list.event,
                  })}
                >
                  <bdi>{shown(list.name)}</bdi>
                </a>
              </th>
              <td><bdi>{shown(list.format)}</bdi></td>
              <td class="number">{shown(list.rank)}</td>
              <td class="number">
                {list.wins === undefined || list.losses === undefined
                  ? shown(undefined)
                  : t('event.wins', {
                      wins: list.wins,
                      losses: list.losses,
                      draws: list.draws ?? 0,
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
    <p class="small explain">{t('player.explain')}</p>
  {:else}
    <EmptyState title={t('player.noLists')} icon="lists" />
  {/if}
</Panel>

<GameNotice game={params.game} releases={data.releases} />

<style>
  .pseudonym {
    margin-block-end: 0;
    overflow-wrap: anywhere;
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
