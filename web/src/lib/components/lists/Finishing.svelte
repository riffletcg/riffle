<!-- What a list lacks from the reader's collection, and what finishing it costs: each line's copies owned and lacking, the cheapest copy and who sells it, and the cost of buying everything from one vendor. -->
<script lang="ts">
  import {untrack} from 'svelte';
  import {finish} from '#lib/lists.ts';
  import {currenciesOf, inMarket, ItemPrices} from '#lib/prices.ts';
  import {money, t} from '#lib/words.ts';
  import type {ResolvedEntry} from 'riffle-core';
  import Panel from '../Panel.svelte';
  import Scrolling from '../Scrolling.svelte';

  interface Props {
    entries: ResolvedEntry[];
    /** The copies of each item the reader's collection holds, when the page can read it. */
    owned?: Map<string, number>;
    /** The market release prices are read from, when there is one. */
    release?: string;
    /** The market the list is played in, such as paper, whose vendors price it. */
    market: string;
    /** Each vendor's name and market, by its code. */
    vendors: Record<string, {name: string; market: string}>;
  }

  const {entries, owned, release, market, vendors}: Props = $props();

  const read = new ItemPrices();
  const reading = $derived(read.reading.size);
  let chosen = $state<string>();

  // Each item new to the list has its prices read once.
  $effect(() => {
    const items = new Set(entries.flatMap(e => e.item_id ?? []));
    if (release) {
      untrack(() => read.read(release, items));
    }
  });

  // Only the prices of vendors in the list's market.
  const sold = $derived(
    new Map(
      [...read.prices].map(([item, each]) => [
        item,
        inMarket(each, vendors, market),
      ]),
    ),
  );
  const currencies = $derived(currenciesOf(sold.values()));
  const currency = $derived(
    chosen && currencies.includes(chosen) ? chosen : (currencies[0] ?? 'USD'),
  );
  const finished = $derived(
    finish(entries, owned ?? new Map(), sold, currency),
  );
  const whole = $derived(finished.baskets.find(basket => basket.complete));
  const vendorName = (vendor: string) => vendors[vendor]?.name ?? vendor;
</script>

<Panel title={t('lists.finish')} id="finish">
  {#if !owned}
    <p class="small">{t('lists.finish.noCollection')}</p>
  {/if}
  <p role="status" class="summary">
    {t('lists.finish.lacking', {lacking: finished.lacking})}
    {#if finished.lacking}
      {#if !release}
        {t('lists.finish.noPrices')}
      {:else if reading}
        {t('lists.finish.loading')}
      {:else}
        {#if finished.cost}
          {t('lists.finish.cost', {cost: money(finished.cost, currency)})}
        {/if}
        {#if whole}
          {t('lists.finish.oneVendor', {
            vendor: vendorName(whole.vendor),
            cost: money(whole.cost, currency),
          })}
        {/if}
        {#if finished.unpriced}
          {t('lists.finish.unpriced', {count: finished.unpriced})}
        {/if}
      {/if}
    {/if}
  </p>
  {#if currencies.length > 1}
    <div class="currency">
      <label for="currency">{t('lists.finish.currency')}</label>
      <select
        id="currency"
        bind:value={() => currency, value => (chosen = value)}
      >
        {#each currencies as each (each)}
          <option value={each}>{each}</option>
        {/each}
      </select>
    </div>
  {/if}
  <Scrolling labelledby="finish">
    <table>
      <thead>
        <tr>
          <th scope="col">{t('set.card')}</th>
          <th scope="col" class="number">{t('lists.finish.owned')}</th>
          <th scope="col" class="number">{t('lists.finish.short')}</th>
          <th scope="col" class="number">{t('lists.finish.price')}</th>
          <th scope="col">{t('lists.finish.vendor')}</th>
        </tr>
      </thead>
      <tbody>
        {#each finished.lines as line (line.line)}
          <tr>
            <th scope="row"><bdi>{line.name}</bdi></th>
            <td class="number">{line.owned}</td>
            <td class="number">{line.lacking}</td>
            <td class="number">
              {#if line.offer}
                {money(line.offer.price, currency)}
              {:else if line.lacking && release && !reading}
                {t('value.unknown')}
              {/if}
            </td>
            <td>{line.offer ? vendorName(line.offer.vendor) : ''}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
  <p class="small rule">{t('lists.finish.rule')}</p>
</Panel>

<style>
  .summary {
    font-weight: 600;
  }

  .currency select {
    max-inline-size: 12rem;
  }

  .rule {
    margin-block: var(--space-2) 0;
  }
</style>
