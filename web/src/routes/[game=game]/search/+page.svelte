<script lang="ts">
  import {resolve} from '$app/paths';
  import {afterNavigate, replaceState} from '$app/navigation';
  import {page} from '$app/state';
  import {tick} from 'svelte';
  import type {QueryError} from 'riffle-core';
  import Callout from '#lib/components/Callout.svelte';
  import Columns from '#lib/components/cards/Columns.svelte';
  import SetCode from '#lib/components/cards/SetCode.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ManaCost from '#lib/components/ManaCost.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {longestSearch, shownAtMost, type Asked} from '#lib/catalog.ts';
  import {askWorker, workers} from '#lib/core.ts';
  import {games} from '#lib/games.ts';
  import {latest} from '#lib/worker.ts';
  import {coreText, list as listOf, money, t} from '#lib/words.ts';
  import type {Served} from './+page.server.ts';
  import {tips} from './tips.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  interface Results extends Served {
    by: 'service' | 'device';
    /** The search text the results answer. */
    q: string;
    /** Why the device could not answer: its cards could not be downloaded, or the search failed. */
    failed?: 'unloaded' | 'failed';
  }

  // The field starts with the search the page was opened with, and is the reader's from then on.
  let q = $state(page.url.searchParams.get('q') ?? '');
  // The price shown is in the currency the page was opened with until the reader chooses another.
  let currency = $derived(data.currency);
  let searching = $state(false);
  // The service's answer, when it gave one, until the device answers.
  let results = $derived<Results | undefined>(
    data.results && {...data.results, by: 'service', q: data.q},
  );
  // What the core finds wrong with the text being typed, shown until it is searched.
  let typed = $state<{q: string; errors: QueryError[]}>({q: '', errors: []});
  const typedErrors = $derived(
    typed.q === q && q !== results?.q ? typed.errors : [],
  );
  let list = $state<HTMLOListElement>();

  const askSearch = latest((asked: Asked) => askWorker('searchItems', asked));
  const askCheck = latest((text: string) =>
    askWorker('checkSearch', params.game, data.search!, text),
  );

  /** Answers the search in the field on this device, with the core in its worker, from a place in the answer. */
  async function answer(from = 0) {
    const text = q;
    searching = true;
    try {
      const answered = await askSearch({
        game: params.game,
        release: data.search!,
        q: text,
        from,
      });
      if (!answered) {
        return;
      }
      const base = {by: 'device', q: text} as const;
      if ('unloaded' in answered) {
        results = {...base, hits: [], total: 0, errors: [], failed: 'unloaded'};
      } else if (from && results) {
        results = {...results, hits: [...results.hits, ...answered.hits]};
      } else {
        results = {...base, ...answered};
      }
    } catch (error) {
      console.error(error);
      results = {
        by: 'device',
        q: text,
        hits: [],
        total: 0,
        errors: [],
        failed: 'failed',
      };
    }
    searching = false;
  }

  /** The query of a search's address, with the currency its prices are shown in unless it is the usual one. */
  function query({currency: chosen, ...asked}: Record<string, string>) {
    return new URLSearchParams(
      chosen === data.currencies[0] ? asked : {...asked, currency: chosen},
    );
  }

  async function search(event: SubmitEvent) {
    if (!data.search || !workers) {
      return;
    }
    event.preventDefault();
    replaceState(
      resolve(`/[game=game]/search?${query({q, currency})}`, {
        game: params.game,
      }),
      {},
    );
    if (q.trim()) {
      await answer();
    } else {
      results = undefined;
    }
  }

  /** Shows the next cards of the answer, and moves to the first of them. */
  async function showMore() {
    const before = results?.hits.length ?? 0;
    await answer(before);
    await tick();
    list?.querySelectorAll('a')[before]?.focus();
  }

  /** Shows the prices in another currency, which needs no new search. */
  function chooseCurrency(event: Event) {
    currency = (event.currentTarget as HTMLSelectElement).value;
    if (results) {
      replaceState(
        resolve(`/[game=game]/search?${query({q: results.q, currency})}`, {
          game: params.game,
        }),
        {},
      );
    }
  }

  // The text is checked a moment after typing stops, so its errors do not flicker as it is typed.
  let waiting: ReturnType<typeof setTimeout> | undefined;
  function checkLater() {
    clearTimeout(waiting);
    const text = q;
    if (!data.search || !workers || !text.trim()) {
      return;
    }
    waiting = setTimeout(async () => {
      const errors = await askCheck(text).catch(() => undefined);
      if (errors) {
        typed = {q: text, errors};
      }
    }, 300);
  }

  /** Starts downloading the core and the game's cards, so the next search is answered at once. */
  function prepare() {
    if (data.search && workers) {
      askWorker('checkSearch', params.game, data.search, '').catch(() => {});
    }
  }

  // A page opened afresh with a search shows the service's answer, and gets
  // the device ready for the next one. A search reached from another page of
  // the site is answered on the device alone.
  afterNavigate(() => {
    q = page.url.searchParams.get('q') ?? '';
    if (data.results) {
      prepare();
    } else if (q.trim() && data.search && workers) {
      void answer();
    }
  });

  /** Says which of the answer's cards are listed: all, the first of them, or a later page's. */
  function listed(shown: Results) {
    if (shown.by === 'service' && data.after) {
      return 'later';
    }
    return shown.hits.length < shown.total ? 'first' : 'all';
  }
</script>

<Head
  title={t('layout.title', {page: t('search.title', {game: name})})}
  description={t('search.description', {game: name})}
/>

<PageHeader
  eyebrow={name}
  title={t('search.title', {game: name})}
  subtitle={t('search.intro', {example: games[params.game].example})}
/>

<Columns>
  <!-- A search the device cannot answer is sent to the server as a new page, which asks the service. -->
  <form method="get" role="search" onsubmit={search} data-sveltekit-reload>
    <Toolbar>
      <div class="grow">
        <label for="q">{t('search.label')}</label>
        <input
          id="q"
          name="q"
          type="search"
          autocomplete="off"
          spellcheck="false"
          enterkeyhint="search"
          maxlength={longestSearch}
          aria-invalid={typedErrors.length > 0}
          aria-describedby={typedErrors.length ? 'q-errors' : undefined}
          bind:value={q}
          oninput={checkLater}
          onfocus={prepare}
        />
      </div>
      {#if data.currencies.length > 1}
        <div>
          <label for="currency">{t('search.currency')}</label>
          <select id="currency" name="currency" onchange={chooseCurrency}>
            {#each data.currencies as each (each)}
              <option value={each} selected={each === currency}>
                {t('search.currencyName', {currency: each})}
              </option>
            {/each}
          </select>
        </div>
      {/if}
      <button disabled={searching}>
        <Icon name="search" size={18} />
        {t('search.button')}
      </button>
    </Toolbar>
    {#if typedErrors.length}
      <ul id="q-errors" class="typed small">
        {#each typedErrors as error, at (at)}
          <li>{coreText(error.code, error.params)}</li>
        {/each}
      </ul>
    {/if}
  </form>

  <div class="summary" role="status" aria-live="polite">
    {#if searching && !results}
      <p>{t('search.searching')}</p>
    {:else if results?.failed === 'unloaded'}
      <p>{t('search.unloaded')}</p>
    {:else if results?.failed}
      <p>{t('search.failed')}</p>
    {:else if results?.problem}
      <p>{t('search.refused')}</p>
    {:else if results?.errors.length}
      <p>{t('search.unreadable')}</p>
    {:else if results}
      <p>
        {t('search.found', {
          count: results.total,
          shown: results.hits.length,
          listed: listed(results),
        })}
      </p>
    {/if}
  </div>

  {#if results?.failed}
    <p class="again">
      <button class="quiet" onclick={() => answer()}>
        {t('search.retry')}
      </button>
      <a
        href={resolve(
          `/[game=game]/search?${query({q: results.q, currency})}`,
          {game: params.game},
        )}
        data-sveltekit-reload
      >
        {t('search.onServer')}
      </a>
    </p>
  {:else if results?.problem}
    <Refusal problem={results.problem} />
  {/if}

  {#if results?.errors.length}
    <Callout tone="warning" compact>
      <ul class="errors">
        {#each results.errors as error, at (at)}
          <li>{coreText(error.code, error.params)}</li>
        {/each}
      </ul>
    </Callout>
  {/if}

  {#if results?.hits.length}
    <ol class="hits" data-answered-by={results.by} bind:this={list}>
      {#each results.hits as hit (hit.item_id)}
        {@const price = hit.prices?.[currency]}
        <li>
          <a
            href={resolve('/[game=game]/card/[item]', {
              game: params.game,
              item: hit.item_id,
            })}
          >
            <bdi>{hit.name}</bdi>
          </a>
          {#if hit.mana_cost}
            <span class="cost"><ManaCost cost={hit.mana_cost} /></span>
          {/if}
          {#if hit.type}
            <span class="type">{hit.type}</span>
          {/if}
          {#if hit.sets?.length}
            <span class="sets">
              <SetCode code={hit.sets[0]} />
              {#if hit.sets.length > 1}
                <span class="more">
                  {t('search.more', {count: hit.sets.length - 1})}
                </span>
              {/if}
            </span>
          {/if}
          {#if price !== undefined}
            <span class="price">
              {t('search.from', {
                price: money(Number(price), currency.toUpperCase()),
              })}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
    <div class="pages">
      {#if results.by === 'device' && results.hits.length < results.total}
        <button class="quiet" disabled={searching} onclick={showMore}>
          {t('search.showMore', {
            count: Math.min(shownAtMost, results.total - results.hits.length),
          })}
        </button>
      {/if}
      {#if results.by === 'service' && data.after}
        <a
          href={resolve(
            `/[game=game]/search?${query({q: results.q, currency})}`,
            {game: params.game},
          )}
        >
          {t('search.firstPage')}
        </a>
      {/if}
      {#if results.by === 'service' && results.next}
        <a
          href={resolve(
            `/[game=game]/search?${query({q: results.q, currency, after: results.next})}`,
            {game: params.game},
          )}
        >
          {t('search.nextPage')}
        </a>
      {/if}
    </div>
    {#if results.hits.some(hit => hit.prices?.[currency] !== undefined)}
      <p class="small">
        {t('search.prices')}
        {#if data.sources.length}
          {t('search.pricesFrom', {sources: listOf(data.sources)})}
        {/if}
      </p>
    {/if}
  {:else if !results}
    <EmptyState title={t('search.start')} icon="search">
      <p>{t('search.startText')}</p>
    </EmptyState>
  {:else if !results.failed && !results.problem && !results.errors.length}
    <EmptyState title={t('search.none')} icon="search">
      {#if results.suggestion}
        <p>
          <a
            href={resolve(
              `/[game=game]/search?${query({q: results.suggestion, currency})}`,
              {game: params.game},
            )}
          >
            {t('search.didYouMean', {name: results.suggestion})}
          </a>
        </p>
      {/if}
      <p>{t('search.noneText')}</p>
    </EmptyState>
  {/if}

  {#snippet side()}
    <Panel title={t('search.tips')} flush>
      <ul class="tips">
        {#each tips[params.game] as tip (tip.q)}
          <li>
            <a
              href={resolve(
                `/[game=game]/search?${new URLSearchParams({q: tip.q})}`,
                {game: params.game},
              )}
            >
              <code>{tip.q}</code>
            </a>
            <span class="small">{t(tip.label)}</span>
          </li>
        {/each}
      </ul>
    </Panel>
    <p class="small">
      <a href={resolve('/[game=game]/search/syntax', {game: params.game})}>
        {t('search.syntax')}
      </a>
    </p>
    <p class="small">
      <a href={resolve('/[game=game]/sets', {game: params.game})}>
        {t('search.sets')}
      </a>
    </p>
  {/snippet}
</Columns>

<GameNotice
  game={params.game}
  releases={data.search ? [`search/${data.search}`] : []}
/>

<style>
  form :global(.toolbar) {
    margin-block-end: var(--space-2);
  }

  /* The button stays beside the field on all but the narrowest screen. */
  form :global(.toolbar > .grow) {
    flex-basis: 12rem;
  }

  .summary p {
    margin-block-end: var(--space-1);
    color: var(--color-text-muted);
    font-size: var(--size-small);
    font-weight: 600;
  }

  .typed {
    margin-block: calc(-1 * var(--space-2)) var(--space-2);
    padding-inline-start: var(--space-2);
    color: var(--tone-bad);
  }

  .again,
  .pages {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin-block-end: var(--space-2);
  }

  .errors {
    padding-inline-start: var(--space-2);
  }

  /*
   * The cards found are a list of rows, each a link the whole row answers to,
   * with the cost, type, sets, and price lined up in columns on a wide screen.
   */
  .hits {
    display: grid;
    grid-template-columns: minmax(10rem, 1.2fr) auto minmax(0, 1fr) auto auto;
    max-inline-size: none;
    margin-block-end: var(--space-3);
    padding: 0;
    overflow: hidden;
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
    list-style: none;
  }

  .hits li {
    position: relative;
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    align-items: center;
    gap: var(--space-2);
    min-block-size: var(--target);
    margin: 0;
    padding: var(--space-1) var(--space-2);
    font-size: var(--size-small);
  }

  .hits li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .hits li:hover {
    background: var(--color-shade);
  }

  .hits a {
    grid-column: 1;
    font-size: var(--size-text);
    font-weight: 600;
    text-decoration: none;
  }

  .hits a::after {
    position: absolute;
    inset: 0;
    content: '';
  }

  .hits a:hover {
    text-decoration: underline;
  }

  .cost {
    grid-column: 2;
  }

  .type {
    grid-column: 3;
    overflow: hidden;
    color: var(--color-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sets {
    grid-column: 4;
    display: flex;
    align-items: center;
    gap: var(--space-0-5);
  }

  .more,
  .price {
    color: var(--color-text-muted);
    white-space: nowrap;
  }

  .price {
    grid-column: 5;
    font-variant-numeric: tabular-nums;
    text-align: end;
  }

  /* On a narrow screen each row is the name and cost over the type, sets, and price. */
  @media (width < 48rem) {
    .hits {
      display: block;
    }

    .hits li {
      grid-template-areas:
        'name name cost'
        'type sets price';
      grid-template-columns: minmax(0, 1fr) auto auto;
      gap: var(--space-0-5) var(--space-1);
    }

    .hits a {
      grid-area: name;
    }

    .cost {
      grid-area: cost;
    }

    .type {
      grid-area: type;
    }

    .sets {
      grid-area: sets;
    }

    .price {
      grid-area: price;
    }
  }

  .tips {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1) 0;
    list-style: none;
  }

  .tips li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 var(--space-2);
    margin: 0;
    padding: var(--space-0-5) var(--space-2);
  }

  .tips a {
    display: inline-flex;
    align-items: center;
    min-block-size: 2rem;
    text-decoration: none;
  }

  .tips code {
    color: var(--color-link);
  }

  .tips a:hover code {
    background: var(--color-tint);
  }
</style>
