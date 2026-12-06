<script lang="ts">
  import {onMount} from 'svelte';
  import Counter from '#lib/components/Counter.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Unlock from '#lib/components/Unlock.svelte';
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
  import {shown, t} from '#lib/words.ts';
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

<h1>{t('collection.title')}</h1>

{#if !data.account}
  <p><Message id="collection.signedOut" /></p>
{:else if !scripts}
  <p>{t('collection.needsScripts')}</p>
{:else if !open}
  <Unlock account={data.account} onunlocked={unlocked} />
{:else}
  <p role="status" class="standing">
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
  </p>
  {#if standing?.refused}
    <Refusal problem={standing.refused} />
  {/if}
  <p class="visually-hidden" aria-live="polite">{announced}</p>
  {#if standing?.unsent}
    <p>{t('collection.disagreed')}</p>
  {/if}

  {#if waiting.length}
    <h2>{t('collection.notices')}</h2>
    <ul>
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
            <button
              type="button"
              class="quiet"
              onclick={() => keepMine(notice)}
            >
              {t('collection.keepMine')}
            </button>
            <button type="button" class="quiet" onclick={() => keep(notice)}>
              {t('collection.keepTheirs')}
            </button>
          {:else if notice.kind === 'refused'}
            <p>{t('collection.refusedChange')}</p>
            <Refusal
              problem={{code: JSON.parse(notice.detail).code, params: {}}}
            />
            <button type="button" class="quiet" onclick={() => keep(notice)}>
              {t('collection.dismiss')}
            </button>
          {:else}
            {t('collection.notice', {kind: notice.kind})}
            <button type="button" class="quiet" onclick={() => keep(notice)}>
              {t('collection.dismiss')}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <h2 id="add">{t('collection.add.heading')}</h2>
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

  <label for="import">{t('collection.import')}</label>
  <input id="import" type="file" accept=".csv,text/csv" onchange={importFile} />

  {#if report}
    <h3 id="report">{t('collection.report')}</h3>
    <ul aria-labelledby="report">
      {#each report as line (line.line)}
        <li>
          {t('collection.line', {
            line: line.line,
            text: line.text,
            status: line.status,
          })}
        </li>
      {/each}
    </ul>
  {/if}

  <h2 id="lots">{t('collection.lots', {count: lots.length})}</h2>
  {#if lots.length}
    <Scrolling labelledby="lots">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('set.card')}</th>
            <th scope="col">{t('card.set')}</th>
            <th scope="col">{t('card.finishes')}</th>
            <th scope="col" class="number">{t('collection.quantity')}</th>
            <th scope="col">{t('collection.cost')}</th>
            <th scope="col">{t('collection.change')}</th>
          </tr>
        </thead>
        <tbody>
          {#each lots as lot (lot.id)}
            {@const printing = describe(lot.record.product_id, catalog)}
            <tr>
              <th scope="row">
                <bdi>{printing?.name ?? lot.record.product_id}</bdi>
              </th>
              <td>
                {printing
                  ? `${printing.set} ${printing.number}`
                  : t('value.unknown')}
              </td>
              <td>{shown(lot.record.finish)}</td>
              <td class="number">{lot.quantity ?? 0}</td>
              <td>{t('value.unknown')}</td>
              <td>
                <Counter
                  name={printing?.name ?? lot.record.product_id}
                  count={lot.quantity ?? 0}
                  onchange={by => step(lot, by)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
    <button type="button" onclick={download}>{t('collection.export')}</button>
  {:else}
    <p>{t('collection.empty')}</p>
  {/if}
{/if}

<style>
  .standing {
    font-weight: bold;
  }
</style>
