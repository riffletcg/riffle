<!-- The collection's gains and losses, as the core works them out from the ledger: the totals of each year, currency, and holding period, then each sale, both as tables, with how they are worked out. -->
<script lang="ts">
  import {coreText, money, number, t} from '#lib/words.ts';
  import type {Gains, Money} from 'riffle-core';
  import EmptyState from '../EmptyState.svelte';
  import Panel from '../Panel.svelte';
  import Scrolling from '../Scrolling.svelte';
  import {printingName} from './printing.ts';

  interface Props {
    gains: Gains;
    /** Each lot's name as a reader knows it, by the lot's id, for a sale whose card the gains do not name. */
    names: ReadonlyMap<string, string>;
  }

  const {gains, names}: Props = $props();

  const totals = $derived(gains.totals ?? []);
  const disposals = $derived(gains.lots ?? []);

  /** An amount as a reader sees it, or unknown when the ledger does not say. */
  const amountOf = (value?: Money) =>
    value ? money(value.amount, value.currency) : t('value.unknown');
  // A total of copies whose day of purchase is unknown has no holding period:
  // the core gives null for it, and a sale leaves it out.
  const held = (long?: boolean | null) =>
    t('collection.gains.held', {
      held: typeof long === 'boolean' ? String(long) : 'unknown',
    });
</script>

<Panel title={t('collection.gains.heading')} id="gains">
  <p>{t('collection.gains.explain')}</p>
  {#each gains.problems ?? [] as problem, at (at)}
    <p class="small">{coreText(problem.code, problem.params)}</p>
  {/each}
  {#if totals.length}
    <h3 id="gain-totals">{t('collection.gains.totals')}</h3>
    <Scrolling labelledby="gain-totals">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('collection.gains.year')}</th>
            <th scope="col">{t('collection.currency')}</th>
            <th scope="col">{t('collection.gains.period')}</th>
            <th scope="col" class="number">{t('collection.gains.copies')}</th>
            <th scope="col" class="number">{t('collection.gains.cost')}</th>
            <th scope="col" class="number">{t('collection.gains.proceeds')}</th>
            <th scope="col" class="number">{t('collection.gains.gain')}</th>
          </tr>
        </thead>
        <tbody>
          {#each totals as total (`${total.year} ${total.currency} ${total.long_term}`)}
            <tr>
              <th scope="row">{total.year}</th>
              <td>{total.currency}</td>
              <td>{held(total.long_term)}</td>
              <td class="number">{number(total.quantity)}</td>
              <td class="number">
                {money(total.cost, total.currency)}
              </td>
              <td class="number">
                {money(total.proceeds, total.currency)}
              </td>
              <td class="number">
                {money(total.gain, total.currency)}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {/if}
  {#if disposals.length}
    <h3 id="gain-sales">{t('collection.gains.sales')}</h3>
    <Scrolling labelledby="gain-sales">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('collection.record.lot')}</th>
            <th scope="col">{t('collection.gains.acquired')}</th>
            <th scope="col">{t('collection.gains.disposed')}</th>
            <th scope="col">{t('collection.gains.period')}</th>
            <th scope="col" class="number">{t('collection.gains.copies')}</th>
            <th scope="col" class="number">{t('collection.gains.cost')}</th>
            <th scope="col" class="number">{t('collection.gains.proceeds')}</th>
            <th scope="col" class="number">{t('collection.gains.gain')}</th>
          </tr>
        </thead>
        <tbody>
          {#each disposals as lot, at (at)}
            <tr>
              <th scope="row">
                <bdi>
                  {lot.holding
                    ? printingName(lot.holding.printing)
                    : (names.get(lot.holding_id) ?? lot.holding_id)}
                </bdi>
              </th>
              <td>
                {lot.acquired_on
                  ? t('collection.gains.day', {day: new Date(lot.acquired_on)})
                  : t('value.unknown')}
              </td>
              <td>
                {t('collection.gains.day', {day: new Date(lot.disposed_on)})}
              </td>
              <td>{held(lot.long_term)}</td>
              <td class="number">{number(lot.quantity)}</td>
              <td class="number">{amountOf(lot.cost)}</td>
              <td class="number">{amountOf(lot.proceeds)}</td>
              <td class="number">{amountOf(lot.gain)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
    <p class="small">{t('collection.gains.notAdvice')}</p>
  {:else}
    <EmptyState title={t('collection.gains.none')} icon="collection" />
  {/if}
</Panel>
