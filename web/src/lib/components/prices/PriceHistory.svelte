<!-- A printing's prices over time, from a day the reader picks: one chart for each vendor, finish, and currency, or why there is none. -->
<script lang="ts">
  import type {Series} from '#lib/prices.ts';
  import {finishName, t} from '#lib/words.ts';
  import KeptQuery from '../KeptQuery.svelte';
  import Toolbar from '../Toolbar.svelte';
  import PriceChart from './PriceChart.svelte';

  interface Props {
    /** The id each chart's is made from. */
    id: string;
    /** Each line, or nothing when the history could not be read. */
    history: Series[] | undefined;
    /** The first day shown, as `YYYY-MM-DD`, when the reader picked one. */
    since?: string;
  }

  const {id, history, since}: Props = $props();
</script>

<form method="get">
  <KeptQuery sets={['since']} />
  <Toolbar>
    <div>
      <label for="{id}-since">{t('prices.history.since')}</label>
      <input
        id="{id}-since"
        name="since"
        type="date"
        value={since ?? ''}
        aria-describedby="{id}-since-help"
      />
    </div>
    <button class="quiet">{t('prices.show')}</button>
  </Toolbar>
  <p id="{id}-since-help" class="small">{t('prices.history.sinceHelp')}</p>
</form>

{#if !history}
  <p>{t('prices.history.unavailable')}</p>
{:else if !history.length}
  <p>{t('prices.history.none')}</p>
{:else}
  <p class="small">{t('prices.history.about')}</p>
  <div class="charts">
    {#each history as line, at (at)}
      <PriceChart
        id="{id}-{at}"
        title={t('prices.series', {
          vendor: line.vendor,
          finish: finishName(line.finish),
          currency: line.currency,
        })}
        currency={line.currency}
        days={line.days}
      />
    {/each}
  </div>
{/if}

<style>
  form {
    margin-block-end: var(--space-2);
  }

  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-2);
  }
</style>
