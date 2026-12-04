<script lang="ts">
  import {enhance} from '$app/forms';
  import {onMount} from 'svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {describe, printingOf} from '#lib/collection.ts';
  import {loadCore} from '#lib/core.ts';
  import {games as named, type Game} from '#lib/games.ts';
  import {person} from '#lib/people.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import type {TradeLine, TradeView} from '#lib/trades.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const games = Object.keys(named) as Game[];
  let game = $state<Game>('mtg');
  // The search tables of every game, once the page has read them, to name printings by.
  let catalogs = $state.raw<SearchData[]>([]);
  let unmatched = $state<string[]>([]);

  onMount(() => {
    const release = data.me && data.search;
    if (release) {
      void Promise.all(games.map(each => loadSearchData(each, release))).then(
        read => (catalogs = read),
      );
    }
  });

  const who = (id: string) =>
    person(id, data.me ?? '', data.me ? data.names : {});

  /** A line of a trade, in words: copies of a printing, or an amount of money. */
  function lineWords(line: TradeLine): string {
    if (line.product_id) {
      const printing = describe(line.product_id, catalogs);
      return t('trades.copies', {
        count: line.qty ?? 0,
        name: printing
          ? t('trades.printing', printing)
          : t('trades.printingId', {id: line.product_id}),
      });
    }
    return t('trades.cash', {
      amount: line.cash_amount ?? '',
      currency: line.currency ?? '',
    });
  }

  const sides = (trade: TradeView) =>
    (['proposer', 'counterparty'] as const).map(side => {
      const id =
        side === 'proposer' ? trade.proposer_id : trade.counterparty_id;
      return {
        side,
        words: t('trades.gives', {
          who: who(id),
          you: id === data.me ? 'yes' : 'no',
        }),
        lines: trade.lines.filter(line => line.side === side),
      };
    });

  const stateWords: Record<TradeView['state'], MessageKey> = {
    offered: 'trades.state.offered',
    accepted: 'trades.state.accepted',
    declined: 'trades.state.declined',
    withdrawn: 'trades.state.withdrawn',
  };

  /**
   * Matches the cards each side gives to printings on the device, as the
   * collection does, and sends them with the form; a line that matches no
   * card stops the offer and is named.
   */
  async function matchCards({
    formData,
    cancel,
  }: {
    formData: FormData;
    cancel: () => void;
  }) {
    const core = await loadCore();
    const catalog = await loadSearchData(game, data.search!);
    const lines: TradeLine[] = [];
    const missed: string[] = [];
    for (const side of ['proposer', 'counterparty'] as const) {
      const text = String(formData.get(`${side}-cards`) ?? '');
      const resolved = core.resolve_list(
        core.parse_list(game, text),
        catalog.listNames,
        catalog.listProducts,
        catalog.release,
      );
      for (const line of resolved.entries) {
        const product = printingOf(line, catalog);
        if (product) {
          lines.push({side, product_id: product, qty: line.entry.count});
        } else {
          missed.push(line.entry.input);
        }
      }
    }
    unmatched = missed;
    if (missed.length) {
      cancel();
      return;
    }
    formData.set('printings', JSON.stringify(lines));
  }
</script>

<Head
  title={t('layout.title', {page: t('trades.title')})}
  description={t('trades.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

<h1>{t('trades.title')}</h1>
<p>{t('trades.intro')}</p>
{#if !data.me}
  <p><Message id="trades.signedOut" /></p>
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status">
    {#if form?.offered}{t('trades.offered')}{/if}
  </p>

  <h2 id="trades">{t('trades.yours')}</h2>
  {#if data.trades.length}
    <ul aria-labelledby="trades" class="trades">
      {#each data.trades as trade (trade.trade_id)}
        {@const yours = trade.proposer_id === data.me}
        <li>
          <h3>
            {t('trades.between', {
              proposer: who(trade.proposer_id),
              counterparty: who(trade.counterparty_id),
              at: new Date(trade.offered_at),
            })}
          </h3>
          <p>{t(stateWords[trade.state])}</p>
          {#if trade.moderation === 'held'}
            <p>{t('trades.held')}</p>
          {/if}
          {#if trade.note}
            <p><bdi>{trade.note}</bdi></p>
          {/if}
          {#each sides(trade) as side (side.side)}
            <p class="side">{side.words}</p>
            {#if side.lines.length}
              <ul>
                {#each side.lines as line, at (at)}
                  <li><bdi>{lineWords(line)}</bdi></li>
                {/each}
              </ul>
            {:else}
              <p>{t('trades.nothing')}</p>
            {/if}
          {/each}
          {#if trade.state === 'offered'}
            <form method="post" action="?/answer" use:enhance>
              <input type="hidden" name="trade" value={trade.trade_id} />
              {#if yours}
                <button name="state" value="withdrawn">
                  {t('trades.withdraw')}
                </button>
              {:else}
                <button name="state" value="accepted">
                  {t('trades.accept')}
                </button>
                <button name="state" value="declined">
                  {t('trades.decline')}
                </button>
              {/if}
            </form>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t('trades.none')}</p>
  {/if}

  <h2>{t('trades.offer')}</h2>
  {#if data.partners.length}
    <p>{t('trades.offerExplain')}</p>
    <noscript><p>{t('trades.needsScripts')}</p></noscript>
    {#if unmatched.length}
      <p role="alert">
        {t('trades.unmatched', {lines: unmatched.join(', ')})}
      </p>
    {/if}
    <form method="post" action="?/offer" use:enhance={matchCards}>
      <label for="counterparty">{t('trades.with')}</label>
      <select id="counterparty" name="counterparty">
        {#each data.partners as partner (partner)}
          <option value={partner}>{who(partner)}</option>
        {/each}
      </select>
      <label for="game">{t('trades.game')}</label>
      <select id="game" bind:value={game}>
        {#each games as each (each)}
          <option value={each}>{t(named[each].name)}</option>
        {/each}
      </select>
      <label for="proposer-cards">{t('trades.youGive')}</label>
      <p id="cards-help" class="small">{t('trades.cardsHelp')}</p>
      <textarea
        id="proposer-cards"
        name="proposer-cards"
        aria-describedby="cards-help"
        spellcheck="false"></textarea>
      <label for="counterparty-cards">{t('trades.theyGive')}</label>
      <textarea
        id="counterparty-cards"
        name="counterparty-cards"
        aria-describedby="cards-help"
        spellcheck="false"></textarea>
      <fieldset>
        <legend>{t('trades.money')}</legend>
        <p id="money-help" class="small">{t('trades.moneyHelp')}</p>
        {#each ['proposer', 'counterparty'] as side (side)}
          <label for="{side}-cash">
            {t('trades.cashFrom', {side})}
          </label>
          <input
            id="{side}-cash"
            name="{side}-cash"
            inputmode="decimal"
            pattern="\d+(\.\d+)?"
            aria-describedby="money-help"
          />
          <label for="{side}-currency">
            {t('trades.currencyFrom', {side})}
          </label>
          <input
            id="{side}-currency"
            name="{side}-currency"
            maxlength="3"
            autocomplete="off"
            aria-describedby="money-help"
          />
        {/each}
      </fieldset>
      <label for="note">{t('trades.note')}</label>
      <textarea id="note" name="note" maxlength="500"></textarea>
      <button>{t('trades.offerIt')}</button>
    </form>
  {:else}
    <p>{t('trades.noPartners')}</p>
  {/if}
{/if}

<style>
  .trades {
    padding: 0;
    list-style: none;
  }

  .trades > li {
    margin-block-end: var(--space-3);
  }

  .side {
    margin-block-end: 0;
    font-weight: bold;
  }

  fieldset {
    margin-block: var(--space-2);
  }
</style>
