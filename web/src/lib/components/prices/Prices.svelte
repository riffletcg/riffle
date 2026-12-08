<!-- A printing's prices: each vendor's in each finish and condition, sold and bought, then graded copies and crafting costs, each shown also in a currency the reader picks, with whose prices they are. -->
<script lang="ts" module>
  /** One vendor's prices of a printing in one finish, language, and condition: what it sells and buys at. */
  export interface Offer {
    vendor: string;
    market: string;
    finish: string;
    lang: string;
    /** The condition, in its scale's words. */
    condition: string;
    /** The condition's place on its scale, best first. */
    rank: number;
    currency: string;
    date: string;
    sell?: number;
    buy?: number;
  }

  /** A vendor's price of a copy one grader graded. */
  export interface Graded {
    vendor: string;
    grader: string;
    grade: string;
    finish: string;
    kind: string;
    amount: number;
    currency: string;
    date: string;
  }

  /** What a digital printing costs to craft, from a day. */
  export interface Craft {
    finish: string;
    currency: string;
    cost: number;
    valid_from: string;
  }
</script>

<script lang="ts">
  import {page} from '$app/state';
  import {convert, type Rate} from '#lib/prices.ts';
  import {finishName, t} from '#lib/words.ts';
  import KeptQuery from '../KeptQuery.svelte';
  import Message from '../Message.svelte';
  import Scrolling from '../Scrolling.svelte';
  import Toolbar from '../Toolbar.svelte';
  import {amount} from './amount.ts';

  interface Props {
    /** The id the tables are named from. */
    id: string;
    offers: Offer[];
    graded: Graded[];
    craft: Craft[];
    /** The sources the page's prices are from, each credited. */
    sources: string[];
    rates: Rate[];
    /** The currencies a price can be shown in. */
    convertible: string[];
    /** The currency the reader asked to see each price in as well. */
    currency?: string;
  }

  const {
    id,
    offers,
    graded,
    craft,
    sources,
    rates,
    convertible,
    currency,
  }: Props = $props();

  const currencyNames = $derived(
    new Intl.DisplayNames([page.data.messages.locale], {type: 'currency'}),
  );
  const ratesDay = $derived(
    rates.reduce(
      (newest, rate) => (rate.date > newest ? rate.date : newest),
      '',
    ),
  );
  // A vendor's language is named only when its prices differ between languages.
  const languages = $derived(new Set(offers.map(offer => offer.lang)).size > 1);

  /** The amount in the currency the reader asked for, when a rate links the two. */
  function converted(value: number | undefined, from: string) {
    const shown =
      value === undefined || !currency || currency === from
        ? undefined
        : convert(value, from, currency, rates);
    return shown === undefined
      ? undefined
      : t('prices.converted', {amount: amount(shown, currency!)});
  }
</script>

{#snippet price(value: number | undefined, from: string)}
  {@const also = converted(value, from)}
  {amount(value, from)}
  {#if also}
    <span class="converted">{also}</span>
  {/if}
{/snippet}

{#if convertible.length}
  <form method="get">
    <KeptQuery sets={['currency']} />
    <Toolbar>
      <div>
        <label for="{id}-currency">{t('prices.showIn')}</label>
        <select id="{id}-currency" name="currency">
          <option value="">{t('prices.asGiven')}</option>
          {#each convertible as code (code)}
            <option value={code} selected={code === currency}>
              {t('prices.currency', {
                name: currencyNames.of(code) ?? code,
                code,
              })}
            </option>
          {/each}
        </select>
      </div>
      <button class="quiet">{t('prices.show')}</button>
    </Toolbar>
  </form>
{/if}

{#if offers.length}
  <Scrolling labelledby={id}>
    <table>
      <thead>
        <tr>
          <th scope="col">{t('prices.vendor')}</th>
          <th scope="col">{t('card.finishes')}</th>
          {#if languages}
            <th scope="col">{t('card.lang')}</th>
          {/if}
          <th scope="col">{t('prices.condition')}</th>
          <th scope="col" class="number">{t('prices.sell')}</th>
          <th scope="col" class="number">{t('prices.buy')}</th>
          <th scope="col">{t('prices.day')}</th>
        </tr>
      </thead>
      <tbody>
        {#each offers as offer, at (at)}
          <tr>
            <th scope="row">
              <bdi>{offer.vendor}</bdi>
              <span class="market">
                {t('card.market', {market: offer.market})}
              </span>
            </th>
            <td>{finishName(offer.finish)}</td>
            {#if languages}
              <td>{offer.lang}</td>
            {/if}
            <td><bdi>{offer.condition}</bdi></td>
            <td class="number">{@render price(offer.sell, offer.currency)}</td>
            <td class="number">{@render price(offer.buy, offer.currency)}</td>
            <td>{t('set.day', {day: new Date(offer.date)})}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{:else}
  <p>{t('prices.none')}</p>
{/if}

{#if graded.length}
  <h3 id="{id}-graded">{t('prices.graded')}</h3>
  <Scrolling labelledby="{id}-graded">
    <table>
      <thead>
        <tr>
          <th scope="col">{t('prices.vendor')}</th>
          <th scope="col">{t('prices.grader')}</th>
          <th scope="col">{t('card.finishes')}</th>
          <th scope="col">{t('prices.kind')}</th>
          <th scope="col" class="number">{t('prices.price')}</th>
          <th scope="col">{t('prices.day')}</th>
        </tr>
      </thead>
      <tbody>
        {#each graded as copy, at (at)}
          <tr>
            <th scope="row"><bdi>{copy.vendor}</bdi></th>
            <td>
              {t('prices.grade', {grader: copy.grader, grade: copy.grade})}
            </td>
            <td>{finishName(copy.finish)}</td>
            <td>{t('prices.kind.name', {kind: copy.kind})}</td>
            <td class="number">{@render price(copy.amount, copy.currency)}</td>
            <td>{t('set.day', {day: new Date(copy.date)})}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{/if}

{#if craft.length}
  <h3 id="{id}-craft">{t('prices.craft')}</h3>
  <Scrolling labelledby="{id}-craft">
    <table>
      <thead>
        <tr>
          <th scope="col">{t('card.finishes')}</th>
          <th scope="col" class="number">{t('prices.cost')}</th>
          <th scope="col">{t('prices.since')}</th>
        </tr>
      </thead>
      <tbody>
        {#each craft as cost, at (at)}
          <tr>
            <th scope="row">{finishName(cost.finish)}</th>
            <td class="number">{amount(cost.cost, cost.currency)}</td>
            <td>{t('set.day', {day: new Date(cost.valid_from)})}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{/if}

<div class="small credits">
  {#if currency && ratesDay}
    <p>{t('prices.rates', {day: new Date(ratesDay)})}</p>
  {/if}
  {#each sources as source (source)}
    <p><Message id="prices.credit" values={{source}} /></p>
  {/each}
</div>

<style>
  form {
    margin-block-end: var(--space-2);
  }

  h3 {
    margin-block: var(--space-3) var(--space-1);
    font-size: var(--size-text);
  }

  .market,
  .converted {
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 400;
  }

  .credits {
    margin-block-start: var(--space-2);
  }

  .credits p {
    margin-block-end: var(--space-0-5);
  }
</style>
