<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import EstimateChart from '#lib/components/EstimateChart.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {games} from '#lib/games.ts';
  import {fewMatches} from '#lib/statistics.ts';
  import {list as listOf, number, percent, shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const game = $derived(t(games[params.game].name));
  const title = $derived(
    t('archetype.title', {
      archetype: data.archetype,
      format: data.formatName ?? data.format,
    }),
  );
  const range = ({low, high}: {low: number; high: number}) => ({
    low: percent(low),
    high: percent(high),
  });

  const bars = $derived([
    {
      label: t('archetype.everyOther'),
      estimate: data.overall.estimate,
      note: number(data.overall.draws),
    },
    ...data.opponents.map(({label, draws, estimate}) => ({
      label: estimate.n < fewMatches ? t('chart.few', {label}) : label,
      estimate,
      note: number(draws),
    })),
  ]);
  const metagame = $derived(
    `${resolve('/[game=game]/metagame', {game: params.game})}?format=${encodeURIComponent(data.format)}&days=${data.days}`,
  );
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('archetype.description', {
    archetype: data.archetype,
    format: data.formatName ?? data.format,
    game,
  })}
/>

<PageHeader eyebrow={game} title={data.archetype}>
  <p class="facts">
    <Badge tone="info"><bdi>{data.formatName ?? data.format}</bdi></Badge>
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where it is made, with the format and span as its query -->
    <a href={metagame}>
      {t('archetype.back', {format: data.formatName ?? data.format})}
    </a>
  </p>
</PageHeader>

<form method="get">
  <Toolbar>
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
    {
      label: t('archetype.stat.share'),
      value: percent(data.share.value),
      note: t('archetype.stat.shareOf', {
        count: data.share.successes,
        total: data.share.n,
        ...range(data.share),
      }),
    },
    {
      label: t('archetype.stat.winRate'),
      value: percent(data.overall.estimate.value),
      note: Number.isFinite(data.overall.estimate.low)
        ? t('archetype.stat.interval', range(data.overall.estimate))
        : undefined,
    },
    {label: t('archetype.stat.matches'), value: data.overall.estimate.n},
    {
      label: t('metagame.best'),
      value: data.best
        ? t('metagame.finish', {
            rank: data.best.rank ?? 'none',
            wins: data.best.wins,
          })
        : shown(undefined),
    },
  ]}
/>

{#if data.share.successes}
  <Panel title={t('archetype.winRate')} id="win-rate">
    {#if data.overall.estimate.n}
      <EstimateChart
        id="matchups"
        title={t('archetype.chart.title', {archetype: data.archetype})}
        description={t('archetype.chart.description', {
          archetype: data.archetype,
          mirrors: data.mirrors,
          few: fewMatches,
        })}
        column={t('archetype.opponent')}
        counted={t('archetype.won')}
        measure={t('archetype.winRate')}
        notes={t('archetype.drawn')}
        {bars}
      />
    {:else}
      <p class="small">{t('archetype.noMatches')}</p>
    {/if}
  </Panel>

  <Panel title={t('archetype.cards')} id="cards" flush>
    <p class="small explain">{t('archetype.cardsExplain')}</p>
    {#each data.sections as { section, cards } (section)}
      {@const id = `cards-${section}`}
      <h3 {id} class="section">{t('deck.section', {section})}</h3>
      <Scrolling labelledby={id}>
        <table>
          <thead>
            <tr>
              <th scope="col">{t('archetype.card')}</th>
              <th scope="col" class="number">{t('archetype.listsPlaying')}</th>
              <th scope="col" class="number">{t('chart.share')}</th>
              <th scope="col" class="number">{t('chart.interval')}</th>
              <th scope="col" class="number">{t('archetype.mean')}</th>
              <th scope="col">{t('archetype.copies')}</th>
            </tr>
          </thead>
          <tbody>
            {#each cards as card (card.item ?? card.name)}
              <tr>
                <th scope="row">
                  {#if card.item}
                    <a
                      href={resolve('/[game=game]/card/[item]', {
                        game: params.game,
                        item: card.item,
                      })}
                    >
                      <bdi>{card.name}</bdi>
                    </a>
                  {:else}
                    <bdi>{card.name}</bdi>
                  {/if}
                </th>
                <td class="number">
                  {t('chart.ofTotal', {
                    count: card.estimate.successes,
                    total: card.estimate.n,
                  })}
                </td>
                <td class="number">{percent(card.estimate.value)}</td>
                <td class="number">
                  {t('chart.range', range(card.estimate))}
                </td>
                <td class="number">{number(card.mean)}</td>
                <td>
                  {listOf(
                    card.counts.map(each => t('archetype.copiesIn', each)),
                  )}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
    {/each}
  </Panel>

  <Panel title={t('archetype.lists')} id="lists" flush>
    {#if data.held > data.events}
      <p class="small explain">
        {t('archetype.listsCapped', {read: data.events, held: data.held})}
      </p>
    {/if}
    <Scrolling labelledby="lists">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('event.date')}</th>
            <th scope="col">{t('metagame.event')}</th>
            <th scope="col" class="number">{t('event.rank')}</th>
            <th scope="col" class="number">{t('event.record')}</th>
            <th scope="col">{t('event.list')}</th>
            <th scope="col">{t('archetype.player')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.lists as list (list.id)}
            <tr>
              <td class="date">{t('set.day', {day: new Date(list.date)})}</td>
              <th scope="row">
                <a
                  href={resolve('/[game=game]/event/[event]', {
                    game: params.game,
                    event: list.event,
                  })}
                >
                  <bdi>{shown(list.eventName)}</bdi>
                </a>
              </th>
              <td class="number">{shown(list.rank)}</td>
              <td class="number">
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
              <td>
                {#if list.player}
                  <a
                    href={resolve('/[game=game]/player/[player]', {
                      game: params.game,
                      player: list.player,
                    })}
                  >
                    {t('archetype.playerLink')}<span class="visually-hidden">
                      {t('archetype.playerOf', {
                        rank: list.rank ?? 'none',
                        event: shown(list.eventName),
                      })}
                    </span>
                  </a>
                {:else}
                  {shown(undefined)}
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>
{:else}
  <EmptyState title={t('archetype.none')} icon="chart">
    <p>{t('archetype.noneText')}</p>
  </EmptyState>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin-block-end: 0;
  }

  .span {
    align-self: center;
    margin: 0;
  }

  .explain {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .section {
    margin: 0;
    padding: var(--space-1-5) var(--space-2) var(--space-1);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .date {
    white-space: nowrap;
  }
</style>
