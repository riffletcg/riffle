<script lang="ts">
  import {onMount} from 'svelte';
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import Counter from '#lib/components/Counter.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import Unlock from '#lib/components/Unlock.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {
    acquisitions,
    change,
    csvAsListText,
    describe,
    toCsv,
    type Holding,
    type Matched,
    type Transaction,
  } from '#lib/collection.ts';
  import {loadCore} from '#lib/core.ts';
  import {games, type Game} from '#lib/games.ts';
  import {
    apply,
    dismiss,
    isUnlocked,
    newId,
    notices,
    rows,
    sync,
    watch,
    type Shown,
    type Standing,
  } from '#lib/saved.ts';
  import {finishName, shown, t} from '#lib/words.ts';
  import type {Notice} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  let scripts = $state(false);
  let open = $state(false);
  let lots = $state<Shown<Holding>[]>([]);
  let waiting = $state<Notice[]>([]);
  let standing = $state<Standing>();
  let catalog = $state<SearchData[]>([]);
  let game = $state<Game>('mtg');
  let adding = $state('');
  let report = $state<Matched[]>();
  let announced = $state('');
  // Whether the lots have been read from the local database once.
  let loaded = $state(false);
  let query = $state('');

  // Each lot with the printing it is of, by the card's name; lots of one
  // printing keep the order they were saved in.
  const named = $derived(
    lots
      .map(lot => {
        const printing = describe(lot.record.product_id, catalog);
        return {lot, printing, name: printing?.name ?? lot.record.product_id};
      })
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
  const found = $derived.by(() => {
    const words = query.trim().toLocaleLowerCase();
    return named.filter(({name, printing}) =>
      `${name} ${printing?.set ?? ''} ${printing?.number ?? ''}`
        .toLocaleLowerCase()
        .includes(words),
    );
  });
  const stats = $derived([
    {
      label: t('collection.cards'),
      value: lots.reduce((sum, lot) => sum + (lot.quantity ?? 0), 0),
    },
    {
      label: t('collection.unique'),
      value: new Set(named.map(({name}) => name)).size,
    },
    {
      label: t('collection.printings'),
      value: new Set(lots.map(lot => lot.record.product_id)).size,
    },
    {
      label: t('collection.sets'),
      value: new Set(named.map(({printing}) => printing?.set).filter(Boolean))
        .size,
    },
  ]);
  const standingTone = $derived<Tone>(
    standing?.state === 'erased' || (standing && !standing.reached)
      ? 'warning'
      : standing?.queued
        ? 'info'
        : 'good',
  );

  // Another device's change is taken as soon as the service accepts it.
  let stopWatching = () => {};

  onMount(() => {
    scripts = true;
    open = data.account ? isUnlocked(data.account) : false;
    if (open) {
      stopWatching = watch(() => void refresh(true));
      void refresh(true);
    }
    // A change still queued when the tab closes is lost where the local
    // database is kept in memory.
    const leaving = (event: BeforeUnloadEvent) => {
      if (standing?.queued && !standing.kept) {
        event.preventDefault();
      }
    };
    const online = () => void refresh(true);
    addEventListener('beforeunload', leaving);
    addEventListener('online', online);
    return () => {
      stopWatching();
      removeEventListener('beforeunload', leaving);
      removeEventListener('online', online);
    };
  });

  async function refresh(withSync: boolean) {
    if (data.search && !catalog.length) {
      catalog = await Promise.all(
        Object.keys(games).map(each => loadSearchData(each, data.search!)),
      );
    }
    if (withSync) {
      standing = await sync();
    }
    lots = (await rows<Holding>('holdings')).filter(
      lot => (lot.quantity ?? 0) !== 0,
    );
    waiting = await notices();
    loaded = true;
  }

  async function unlocked() {
    open = true;
    stopWatching = watch(() => void refresh(true));
    await refresh(true);
  }

  async function record(transactions: Transaction[]) {
    for (const transaction of transactions) {
      await apply('ledger_transactions', transaction.kind, transaction);
    }
    await refresh(false);
    await refresh(true);
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const core = await loadCore();
    const ofGame = catalog[Object.keys(games).indexOf(game)];
    const resolved = core.resolve_list(
      core.parse_list(game, adding),
      ofGame.listNames,
      ofGame.listProducts,
      ofGame.release,
    );
    const made = acquisitions(resolved, ofGame, 'hand', newId);
    report = made.report;
    await record(made.transactions);
    announced = t('collection.added', {count: made.transactions.length});
    if (!made.report.some(line => line.status === 'unmatched')) {
      adding = '';
    }
  }

  async function importFile(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0];
    if (!file) {
      return;
    }
    const core = await loadCore();
    const ofGame = catalog[Object.keys(games).indexOf(game)];
    const {listText, products} = csvAsListText(await file.text(), ofGame);
    const resolved = core.resolve_list(
      core.parse_list(game, listText),
      ofGame.listNames,
      ofGame.listProducts,
      ofGame.release,
    );
    for (const entry of resolved.entries) {
      entry.product_id = products.get(entry.entry.line) ?? entry.product_id;
    }
    const made = acquisitions(resolved, ofGame, 'import', newId);
    report = made.report;
    await record(made.transactions);
    announced = t('collection.imported', {count: made.transactions.length});
  }

  async function step(lot: Shown<Holding>, qty: number) {
    await record([change(lot.id, qty)]);
    announced = t('collection.changed', {
      name:
        describe(lot.record.product_id, catalog)?.name ?? lot.record.product_id,
      quantity: (lot.quantity ?? 0) + qty,
    });
  }

  /** Keeps the value the other device saved, which already stands. */
  async function keep(notice: Notice) {
    await dismiss(notice.id);
    await refresh(false);
  }

  /** Keeps this device's values where another device changed the same fields. */
  async function keepMine(notice: Notice) {
    const {fields} = JSON.parse(notice.detail) as {
      fields: Record<string, {mine: unknown}>;
    };
    const mine = Object.fromEntries(
      Object.entries(fields).map(([name, values]) => [name, values.mine]),
    );
    await apply(notice.entity, 'set_fields', mine, notice.row_id);
    await keep(notice);
    standing = await sync();
  }

  function download() {
    const file = new Blob([toCsv(lots, catalog)], {type: 'text/csv'});
    const link = document.createElement('a');
    link.href = URL.createObjectURL(file);
    link.download = 'collection.csv';
    link.click();
    URL.revokeObjectURL(link.href);
  }
</script>

<Head
  title={t('layout.title', {page: t('collection.title')})}
  description={t('collection.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

<PageHeader
  title={t('collection.title')}
  subtitle={t('collection.description')}
>
  {#if data.account && scripts && open}
    <p role="status" class="standing">
      <Status tone={standingTone}>
        {#if standing?.state === 'erased'}
          {t('collection.erased')}
        {:else if standing && !standing.reached}
          {t('collection.offline', {
            queued: standing.queued,
            kept: standing.kept ? 'yes' : 'no',
          })}
        {:else if standing?.queued}
          {t('collection.queued', {queued: standing.queued})}
        {:else}
          {t('collection.saved')}
        {/if}
      </Status>
    </p>
  {/if}
  {#snippet actions()}
    {#if open && lots.length}
      <button type="button" class="quiet" onclick={download}>
        <Icon name="data" size={18} />
        {t('collection.export')}
      </button>
    {/if}
  {/snippet}
</PageHeader>

{#if !data.account}
  <SignedOut
    icon="collection"
    title={t('collection.signedOut')}
    note={t('collection.nothingSaved')}
  />
{:else if !scripts}
  <EmptyState title={t('collection.needsScripts')} icon="collection" />
{:else if !open}
  <div class="locked">
    <span class="mark"><Icon name="collection" size={24} /></span>
    <Unlock account={data.account} onunlocked={unlocked} />
  </div>
{:else}
  {#if standing?.refused}
    <Refusal problem={standing.refused} />
  {/if}
  <p class="visually-hidden" aria-live="polite">{announced}</p>
  {#if standing?.unsent}
    <p><Status tone="info">{t('collection.disagreed')}</Status></p>
  {/if}

  {#if waiting.length}
    <Panel title={t('collection.notices')}>
      <ul class="notices">
        {#each waiting as notice (notice.id)}
          <li>
            {#if notice.kind === 'field_conflict'}
              {@const fields = JSON.parse(notice.detail).fields as Record<
                string,
                {mine: unknown; theirs: unknown}
              >}
              {#each Object.entries(fields) as [name, values] (name)}
                <p>
                  {t('collection.conflict', {
                    field: name,
                    mine: shown(values.mine),
                    theirs: shown(values.theirs),
                  })}
                </p>
              {/each}
              <div class="buttons">
                <button
                  type="button"
                  class="quiet"
                  onclick={() => keepMine(notice)}
                >
                  {t('collection.keepMine')}
                </button>
                <button
                  type="button"
                  class="quiet"
                  onclick={() => keep(notice)}
                >
                  {t('collection.keepTheirs')}
                </button>
              </div>
            {:else if notice.kind === 'refused'}
              <p>{t('collection.refusedChange')}</p>
              <Refusal
                problem={{code: JSON.parse(notice.detail).code, params: {}}}
              />
              <button type="button" class="quiet" onclick={() => keep(notice)}>
                {t('collection.dismiss')}
              </button>
            {:else}
              <p>{t('collection.notice', {kind: notice.kind})}</p>
              <button type="button" class="quiet" onclick={() => keep(notice)}>
                {t('collection.dismiss')}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    </Panel>
  {/if}

  {#if lots.length}
    <Stats {stats} />
  {/if}

  <div class="columns">
    <div>
      {#if lots.length}
        <Toolbar>
          <div class="grow">
            <label for="query">{t('collection.search')}</label>
            <input id="query" type="search" bind:value={query} />
          </div>
        </Toolbar>
        <Panel
          title={t('collection.lots', {count: lots.length})}
          id="lots"
          flush
        >
          {#snippet actions()}
            {#if query.trim()}
              <span class="small">
                {t('collection.showing', {
                  shown: found.length,
                  total: lots.length,
                })}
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
                    <th scope="col" class="number">
                      {t('collection.quantity')}
                    </th>
                    <th scope="col">{t('collection.change')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each found as { lot, printing, name } (lot.id)}
                    <tr>
                      <th scope="row"><bdi>{name}</bdi></th>
                      <td class="set">
                        {printing?.code || t('value.unknown')}
                      </td>
                      <td>
                        {#if lot.record.finish && lot.record.finish !== 'nonfoil'}
                          <Badge tone="brand">
                            {finishName(lot.record.finish)}
                          </Badge>
                        {:else}
                          <span class="plain">
                            {finishName(lot.record.finish)}
                          </span>
                        {/if}
                      </td>
                      <td class="number quantity">{lot.quantity ?? 0}</td>
                      <td class="change">
                        <Counter
                          {name}
                          count={lot.quantity ?? 0}
                          onchange={by => step(lot, by)}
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
      {:else if loaded}
        <EmptyState title={t('collection.empty')} icon="collection">
          <p>{t('collection.emptyHelp')}</p>
        </EmptyState>
      {:else}
        <p class="small">{t('collection.loading')}</p>
      {/if}
    </div>

    <Panel title={t('collection.add.heading')} id="add">
      <form aria-labelledby="add" onsubmit={add}>
        <label for="game">{t('collection.game')}</label>
        <select id="game" bind:value={game}>
          {#each Object.keys(games) as each (each)}
            <option value={each}>{t(games[each as Game].name)}</option>
          {/each}
        </select>
        <label for="cards">{t('collection.add.label')}</label>
        <p id="cards-help" class="small">{t('collection.add.help')}</p>
        <textarea
          id="cards"
          aria-describedby="cards-help"
          bind:value={adding}
          required></textarea>
        <button disabled={!catalog.length}>{t('collection.add.button')}</button>
      </form>

      <div class="import">
        <label for="import">{t('collection.import')}</label>
        <input
          id="import"
          type="file"
          accept=".csv,text/csv"
          onchange={importFile}
        />
      </div>

      {#if report}
        <h3 id="report">{t('collection.report')}</h3>
        <ul aria-labelledby="report" class="report">
          {#each report as line (line.line)}
            <li>
              <Status tone={line.status === 'matched' ? 'good' : 'bad'}>
                {t('collection.line', {
                  line: line.line,
                  text: line.text,
                  status: line.status,
                })}
              </Status>
            </li>
          {/each}
        </ul>
      {/if}
    </Panel>
  </div>
{/if}

<style>
  .standing {
    margin-block-end: 0;
  }

  .locked {
    max-inline-size: 36rem;
    margin-inline: auto;
    padding: var(--space-4) var(--space-3) var(--space-3);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-large);
    background: var(--color-surface);
    box-shadow: var(--shadow-raised);
  }

  .locked > :global(h2) {
    margin-block-start: 0;
  }

  .mark {
    display: grid;
    place-items: center;
    inline-size: 3rem;
    block-size: 3rem;
    margin-block-end: var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--color-tint);
    color: var(--color-link);
  }

  .notices {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notices > li + li {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .notices p {
    margin-block-end: var(--space-1);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 22rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  /* A row is as tall as its buttons, so its words sit level with them. */
  tbody :is(th, td) {
    vertical-align: middle;
  }

  .set {
    white-space: nowrap;
  }

  .plain {
    color: var(--color-text-muted);
  }

  .quantity {
    font-weight: 650;
  }

  .change {
    white-space: nowrap;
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

  textarea {
    min-block-size: 8rem;
  }

  .import {
    margin-block-start: var(--space-3);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .import input {
    margin: 0;
  }

  .report {
    padding: 0;
    list-style: none;
  }
</style>
