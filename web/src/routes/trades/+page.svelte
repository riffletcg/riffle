<script lang="ts">
  import {enhance} from '$app/forms';
  import type {Tone} from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {printingCode} from '#lib/components/collection/printing.ts';
  import type {Printing} from '#lib/collection.ts';
  import {askWorker} from '#lib/core.ts';
  import {games as named, type Game} from '#lib/games.ts';
  import {person, type Place} from '#lib/people.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import type {TradeLine, TradeView} from '#lib/trades.ts';
  import {latest} from '#lib/worker.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../report/moderated.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const games = Object.keys(named) as Game[];
  let game = $state<Game>('mtg');
  // The printings the trades name, once the core's worker has named them from the search tables.
  let printings = $state.raw<Record<string, Printing>>({});
  let unmatched = $state<string[]>([]);

  const naming = latest((release: string, products: string[]) =>
    askWorker('printings', release, products),
  );

  // The trades change as they are offered and answered, so their printings are named again each time.
  $effect(() => {
    const release = data.me && data.search;
    if (release) {
      const products = data.trades.flatMap(trade =>
        trade.lines.flatMap(line => line.product_id ?? []),
      );
      void naming(release, [...new Set(products)]).then(named => {
        printings = named ?? printings;
      });
    }
  });

  const who = (id: string, place?: Place) =>
    person(id, data.me ?? '', data.me ? data.names : {}, place);

  /** A line of a trade, in words: copies of a printing, or an amount of money. */
  function lineWords(line: TradeLine): string {
    if (line.product_id) {
      const printing = printings[line.product_id];
      return t('trades.copies', {
        count: line.qty ?? 0,
        name: printing
          ? t('trades.printing', {
              name: printing.name,
              code: printingCode(printing),
            })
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

  const states: Record<TradeView['state'], {words: MessageKey; tone: Tone}> = {
    offered: {words: 'trades.state.offered', tone: 'warning'},
    accepted: {words: 'trades.state.accepted', tone: 'good'},
    declined: {words: 'trades.state.declined', tone: 'bad'},
    withdrawn: {words: 'trades.state.withdrawn', tone: 'neutral'},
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
    const lines: TradeLine[] = [];
    const missed: string[] = [];
    for (const side of ['proposer', 'counterparty'] as const) {
      const text = String(formData.get(`${side}-cards`) ?? '');
      const matched = await askWorker(
        'linePrintings',
        game,
        data.search!,
        text,
      );
      for (const {entry, product_id} of matched) {
        if (product_id) {
          lines.push({side, product_id, qty: entry.count});
        } else {
          missed.push(entry.input);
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
  indexed={false}
/>

<PageHeader title={t('trades.title')} subtitle={t('trades.description')}>
  {#snippet actions()}
    {#if data.me && data.partners.length}
      <a class="button jump" href="#offer">{t('trades.offer')}</a>
    {/if}
  {/snippet}
</PageHeader>

{#if !data.me}
  <SignedOut
    icon="trades"
    title={t('trades.signedOut')}
    note={t('trades.intro')}
  />
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.offered}
      <Status tone="good">{t('trades.offered')}</Status>
    {/if}
  </p>

  <div class="columns">
    <Panel title={t('trades.yours')} id="trades" flush>
      {#if data.trades.length}
        <ul aria-labelledby="trades" class="trades">
          {#each data.trades as trade (trade.trade_id)}
            {@const yours = trade.proposer_id === data.me}
            {@const state = states[trade.state]}
            <li>
              <div class="top">
                <h3>
                  {t('trades.between', {
                    proposer: who(trade.proposer_id),
                    counterparty: who(trade.counterparty_id, 'inside'),
                    at: new Date(trade.offered_at),
                  })}
                </h3>
                <Status tone={state.tone}>{t(state.words)}</Status>
              </div>
              {#if trade.moderation === 'held'}
                <p class="small">{t('trades.held')}</p>
              {/if}
              {#if !yours}
                <!-- eslint-disable svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
                <a
                  class="small"
                  href={reportHref(
                    {kind: 'trading.trade', id: trade.trade_id},
                    trade.proposer_id,
                  )}
                >
                  {t('trades.report')}
                </a>
                <!-- eslint-enable svelte/no-navigation-without-resolve -->
              {/if}
              {#if trade.note}
                <blockquote><bdi>{trade.note}</bdi></blockquote>
              {/if}
              <div class="sides">
                {#each sides(trade) as side, index (side.side)}
                  {#if index}
                    <span class="swap" aria-hidden="true">
                      <Icon name="trades" />
                    </span>
                  {/if}
                  <div class="side">
                    <h4>{side.words}</h4>
                    {#if side.lines.length}
                      <ul>
                        {#each side.lines as line, at (at)}
                          <li><bdi>{lineWords(line)}</bdi></li>
                        {/each}
                      </ul>
                    {:else}
                      <p class="small">{t('trades.nothing')}</p>
                    {/if}
                  </div>
                {/each}
              </div>
              {#if trade.state === 'offered'}
                <form method="post" action="?/answer" use:enhance>
                  <input type="hidden" name="trade" value={trade.trade_id} />
                  {#if yours}
                    <button name="state" value="withdrawn" class="quiet">
                      {t('trades.withdraw')}
                    </button>
                  {:else}
                    <button name="state" value="accepted">
                      {t('trades.accept')}
                    </button>
                    <button name="state" value="declined" class="quiet">
                      {t('trades.decline')}
                    </button>
                  {/if}
                </form>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <div class="inside">
          <EmptyState title={t('trades.none')} icon="trades">
            <p>{t('trades.intro')}</p>
          </EmptyState>
        </div>
      {/if}
    </Panel>

    <Panel title={t('trades.offer')} id="offer">
      {#if data.partners.length}
        <p class="small">{t('trades.offerExplain')}</p>
        <noscript><p class="small">{t('trades.needsScripts')}</p></noscript>
        {#if unmatched.length}
          <p role="alert" class="unmatched">
            {t('trades.unmatched', {lines: unmatched.join(', ')})}
          </p>
        {/if}
        <form method="post" action="?/offer" use:enhance={matchCards}>
          <Fields>
            <div>
              <label for="counterparty">{t('trades.with')}</label>
              <select id="counterparty" name="counterparty">
                {#each data.partners as partner (partner)}
                  <option value={partner}>{who(partner)}</option>
                {/each}
              </select>
            </div>
            <div>
              <label for="game">{t('trades.game')}</label>
              <select id="game" bind:value={game}>
                {#each games as each (each)}
                  <option value={each}>{t(named[each].name)}</option>
                {/each}
              </select>
            </div>
            <p id="cards-help" class="small wide">{t('trades.cardsHelp')}</p>
            {#each ['proposer', 'counterparty'] as side (side)}
              <div class="give">
                <label for="{side}-cards">
                  {side === 'proposer'
                    ? t('trades.youGive')
                    : t('trades.theyGive')}
                </label>
                <textarea
                  id="{side}-cards"
                  name="{side}-cards"
                  aria-describedby="cards-help"
                  spellcheck="false"></textarea>
                <div class="money">
                  <div>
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
                  </div>
                  <div class="currency">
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
                  </div>
                </div>
              </div>
            {/each}
            <p id="money-help" class="small wide">{t('trades.moneyHelp')}</p>
            <div class="wide">
              <label for="note">{t('trades.note')}</label>
              <textarea id="note" name="note" maxlength="500"></textarea>
            </div>
          </Fields>
          <button>{t('trades.offerIt')}</button>
        </form>
      {:else}
        <EmptyState title={t('trades.noPartners')} icon="account" />
      {/if}
    </Panel>
  </div>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 30rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  /* The form sits beside the trades on a wide screen, so the link to it is needed only on a narrow one. */
  @media (width >= 72rem) {
    .jump {
      display: none;
    }
  }

  @media (width < 72rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .trades {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .trades > li {
    margin: 0;
    padding: var(--space-2);
  }

  .trades > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-0-5) var(--space-2);
    margin-block-end: var(--space-1);
  }

  h3 {
    margin: 0;
    font-size: var(--size-text);
  }

  blockquote {
    margin: 0 0 var(--space-1-5);
    padding-inline-start: var(--space-1-5);
    border-inline-start: 0.1875rem solid var(--color-tint-strong);
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .sides {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: stretch;
    gap: var(--space-1);
    margin-block-end: var(--space-1-5);
  }

  .side {
    padding: var(--space-1-5) var(--space-2);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-small);
    background: var(--color-shade);
  }

  h4 {
    margin: 0 0 var(--space-0-5);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  .side ul {
    margin: 0;
    padding: 0;
    font-size: var(--size-small);
    list-style: none;
  }

  .side p {
    margin: 0;
  }

  .swap {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
  }

  /* On a narrow screen one side sits above the other. */
  @media (width < 36rem) {
    .sides {
      grid-template-columns: minmax(0, 1fr);
    }

    .swap {
      transform: rotate(90deg);
    }
  }

  .trades form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .inside {
    padding: var(--space-2);
  }

  .inside > :global(*) {
    margin: 0;
  }

  .unmatched {
    color: var(--tone-bad);
    font-weight: 600;
  }

  .give {
    display: grid;
    gap: var(--space-1);
  }

  .give label {
    margin: 0;
  }

  .money {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: end;
    gap: var(--space-1);
  }

  .money label {
    font-weight: 500;
  }
</style>
