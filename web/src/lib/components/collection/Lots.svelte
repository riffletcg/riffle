<!-- The collection's lots: a search over them, each lot's printing, finish, copies, and value, buttons that add or take a copy, and the rule each lot is valued by. -->
<script lang="ts">
  import type {Lot, Printing} from '#lib/collection.ts';
  import {valuedCondition} from '#lib/prices.ts';
  import {finishName, t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';
  import Counter from '../Counter.svelte';
  import EmptyState from '../EmptyState.svelte';
  import Panel from '../Panel.svelte';
  import Scrolling from '../Scrolling.svelte';
  import Toolbar from '../Toolbar.svelte';
  import {amount} from '../prices/amount.ts';
  import {printingCode} from './printing.ts';

  interface Props {
    /** Each lot with the printing it holds and the card's name, in the order shown. */
    named: Array<{lot: Lot; printing: Printing; name: string}>;
    /** Each lot's value, when the lots are valued; a lot without one is unknown. */
    values?: Map<string, number | undefined>;
    /** The currency the lots are valued in, and those they can be valued in. */
    currency: string;
    currencies: string[];
    oncurrency: (currency: string) => void;
    /** Called with a lot and the copies to add to it, or to take away. */
    onstep: (lot: Lot, by: number) => void;
  }

  const {named, values, currency, currencies, oncurrency, onstep}: Props =
    $props();

  let query = $state('');

  const found = $derived.by(() => {
    const words = query.trim().toLocaleLowerCase();
    return named.filter(({name, printing}) =>
      `${name} ${printingCode(printing)}`.toLocaleLowerCase().includes(words),
    );
  });
</script>

<Toolbar>
  <div class="grow">
    <label for="query">{t('collection.search')}</label>
    <input id="query" type="search" bind:value={query} />
  </div>
  {#if values && currencies.length > 1}
    <div>
      <label for="currency">{t('collection.currency')}</label>
      <select
        id="currency"
        bind:value={() => currency, value => oncurrency(value)}
      >
        {#each currencies as each (each)}
          <option value={each}>{each}</option>
        {/each}
      </select>
    </div>
  {/if}
</Toolbar>
<Panel title={t('collection.lots', {count: named.length})} id="lots" flush>
  {#snippet actions()}
    {#if query.trim()}
      <span class="small">
        {t('collection.showing', {shown: found.length, total: named.length})}
      </span>
    {/if}
  {/snippet}
  {#if found.length}
    <Scrolling labelledby="lots">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('set.card')}</th>
            <th scope="col">{t('card.set')}</th>
            <th scope="col">{t('card.finishes')}</th>
            <th scope="col" class="number">{t('collection.quantity')}</th>
            {#if values}
              <th scope="col" class="number">{t('collection.value')}</th>
            {/if}
            <th scope="col">{t('collection.change')}</th>
          </tr>
        </thead>
        <tbody>
          {#each found as { lot, printing, name } (lot.id)}
            <tr>
              <th scope="row"><bdi>{name}</bdi></th>
              <td class="set">{printingCode(printing)}</td>
              <td>
                {#if lot.record.holding.finish !== 'normal'}
                  <Badge tone="brand">
                    {finishName(lot.record.holding.finish)}
                  </Badge>
                {:else}
                  <span class="plain">
                    {finishName(lot.record.holding.finish)}
                  </span>
                {/if}
              </td>
              <td class="number quantity">{lot.quantity ?? 0}</td>
              {#if values}
                <td class="number">
                  {#if values.has(lot.id)}
                    {amount(values.get(lot.id), currency)}
                  {/if}
                </td>
              {/if}
              <td class="change">
                <Counter
                  {name}
                  count={lot.quantity ?? 0}
                  onchange={by => onstep(lot, by)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <div class="inside">
      <EmptyState
        title={t('collection.noMatch', {query: query.trim()})}
        icon="search"
      />
    </div>
  {/if}
</Panel>
{#if values}
  <p class="small">
    {t('collection.rule', {condition: valuedCondition ?? 'any'})}
  </p>
{/if}

<style>
  /* A row is as tall as its buttons, so its words sit level with them. */
  tbody :is(th, td) {
    vertical-align: middle;
  }

  .set,
  .change {
    white-space: nowrap;
  }

  .plain {
    color: var(--color-text-muted);
  }

  .quantity {
    font-weight: 650;
  }

  .change :global(button + button) {
    margin-inline-start: var(--space-0-5);
  }

  .inside {
    padding: var(--space-2);
  }

  .inside > :global(*) {
    margin: 0;
  }
</style>
