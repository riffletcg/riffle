<script lang="ts">
  import {resolve} from '$app/paths';
  import {afterNavigate, replaceState} from '$app/navigation';
  import {page} from '$app/state';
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
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {loadSearchData, shownAtMost} from '#lib/catalog.ts';
  import {loadCore} from '#lib/core.ts';
  import {games} from '#lib/games.ts';
  import {coreText, t} from '#lib/words.ts';
  import {found, type Found} from './found.ts';
  import {tips} from './tips.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  interface Results {
    hits: Found[];
    total: number;
    errors: Array<{code: string; params?: Record<string, unknown>}>;
    failed: boolean;
    by: 'service' | 'device';
  }

  // The field starts with the search the page was opened with, and is the reader's from then on.
  let q = $state(page.url.searchParams.get('q') ?? '');
  let searching = $state(false);
  let onDevice = $state<Results>();
  const results = $derived<Results | undefined>(
    onDevice ?? (data.results ? {...data.results, by: 'service'} : undefined),
  );
  const dollars = $derived(
    new Intl.NumberFormat(page.data.messages.locale, {
      style: 'currency',
      currency: 'USD',
    }),
  );
  /** Answers the search in the field on this device, with the core, over the game's search dataset. */
  async function answer() {
    searching = true;
    try {
      const [core, rows] = await Promise.all([
        loadCore(),
        loadSearchData(params.game, data.search!),
      ]);
      const matched = core.search(params.game, q, rows.rows, rows.release);
      const all = found(matched.ids, rows);
      onDevice = {
        hits: all.slice(0, shownAtMost),
        total: all.length,
        errors: matched.errors ?? [],
        failed: false,
        by: 'device',
      };
    } catch {
      onDevice = {hits: [], total: 0, errors: [], failed: true, by: 'device'};
    }
    searching = false;
  }

  async function search(event: SubmitEvent) {
    if (!data.search) {
      return;
    }
    event.preventDefault();
    await answer();
    replaceState(
      resolve(`/[game=game]/search?${new URLSearchParams({q})}`, {
        game: params.game,
      }),
      {},
    );
  }

  // A page opened with a search, by a link or from the header, is answered
  // again on the device, which knows each card's cost, type, sets, and price.
  afterNavigate(() => {
    q = page.url.searchParams.get('q') ?? '';
    onDevice = undefined;
    if (q && data.search) {
      void answer();
    }
  });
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
  <form method="get" role="search" onsubmit={search}>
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
          bind:value={q}
        />
      </div>
      <button disabled={searching}>
        <Icon name="search" size={18} />
        {t('search.button')}
      </button>
    </Toolbar>
  </form>

  <div class="summary" role="status" aria-live="polite">
    {#if results}
      {#if results.failed}
        <p>{t('search.failed')}</p>
      {:else if results.errors.length}
        <p>{t('search.unreadable')}</p>
      {:else}
        <p>
          {t('search.found', {
            count: results.total,
            shown: shownAtMost,
            more: results.total > shownAtMost ? 'yes' : 'no',
          })}
        </p>
      {/if}
    {/if}
  </div>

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
    <ol class="hits" data-answered-by={results.by}>
      {#each results.hits as hit (hit.item_id)}
        <li>
          <a
            href={resolve('/[game=game]/card/[item]', {
              game: params.game,
              item: hit.item_id,
            })}
          >
            <bdi>{hit.name}</bdi>
          </a>
          {#if hit.cost}
            <span class="cost"><ManaCost cost={hit.cost} /></span>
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
          {#if hit.usd !== undefined}
            <span class="price">
              {t('search.from', {price: dollars.format(hit.usd)})}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
  {:else if !results}
    <EmptyState title={t('search.start')} icon="search">
      <p>{t('search.startText')}</p>
    </EmptyState>
  {:else if !results.failed && !results.errors.length}
    <EmptyState title={t('search.none')} icon="search">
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
