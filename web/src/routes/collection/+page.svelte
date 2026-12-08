<script lang="ts">
  import {onMount, untrack} from 'svelte';
  import {SvelteMap} from 'svelte/reactivity';
  import {resolve} from '$app/paths';
  import type {Tone} from '#lib/components/Badge.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Stats, {type Stat} from '#lib/components/Stats.svelte';
  import Unlock from '#lib/components/Unlock.svelte';
  import Adding from '#lib/components/collection/Adding.svelte';
  import Gains from '#lib/components/collection/Gains.svelte';
  import Imports from '#lib/components/collection/Imports.svelte';
  import Lots from '#lib/components/collection/Lots.svelte';
  import Moving from '#lib/components/collection/Moving.svelte';
  import Notices from '#lib/components/collection/Notices.svelte';
  import Recording from '#lib/components/collection/Recording.svelte';
  import {
    printingCode,
    printingName,
  } from '#lib/components/collection/printing.ts';
  import Status from '#lib/components/play/Status.svelte';
  import {amount} from '#lib/components/prices/amount.ts';
  import {
    applied,
    askCollection,
    change,
    choosable,
    ledgerChanges,
    ledgerRows,
    now,
    shownPrinting,
    worth,
    type Choice,
    type Fit,
    type ImportRecord,
    type ImportRowRecord,
    type Lot,
    type LotRecord,
    type Matching,
    type Paid,
    type Printing,
    type Reading,
    type Transaction,
  } from '#lib/collection.ts';
  import {askCore} from '#lib/core.ts';
  import {download} from '#lib/download.ts';
  import type {Game} from '#lib/games.ts';
  import {currenciesOf, inMarket, ItemPrices} from '#lib/prices.ts';
  import type {Problem} from '#lib/problems.ts';
  import {
    apply,
    applyAll,
    dismiss,
    isUnlocked,
    collectionGains,
    localDatabase,
    notices,
    rows,
    sync,
    watch,
    type Shown,
    type Standing,
  } from '#lib/saved.ts';
  import {latest} from '#lib/worker.ts';
  import {t} from '#lib/words.ts';
  import type {Gains as Gained, Imported, Notice} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  let scripts = $state(false);
  let open = $state(false);
  // Every lot, those whose copies are all gone among them, which the gains still name.
  let held = $state<Lot[]>([]);
  // Signed out, the transactions the lots in this tab were made by.
  let ledger = $state<Transaction[]>([]);
  let gains = $state<Gained>();
  let imports = $state<Array<Shown<ImportRecord>>>([]);
  let importRows = $state<Array<Shown<ImportRowRecord>>>([]);
  // The cards and printings each import row a person may choose for could be, by the row's id.
  let importFits = $state<Record<string, Fit[]>>({});
  let waiting = $state<Notice[]>([]);
  let standing = $state<Standing>();
  let refused = $state<Problem>();
  let refusedImport = $state<{id: string; problem: Problem}>();
  let announced = $state('');
  // Whether the lots have been read from the local database once.
  let loaded = $state(false);
  // Whether a signed-out reader has downloaded the lots as they stand.
  let downloaded = $state(true);
  let chosen = $state<string>();

  // Each lot's product and item, once the worker has matched it; one no dataset holds is undefined.
  const matched = new SvelteMap<string, Matching | undefined>();
  const read = new ItemPrices();

  // Signed in, the lots are the local database's once it is unlocked; signed
  // out, they are a price check kept in this tab alone.
  const working = $derived(scripts && (!data.account || open));

  const lots = $derived(held.filter(lot => (lot.quantity ?? 0) > 0));
  // Each lot with the printing it is of, by the card's name; lots of one
  // printing keep the order they were saved in.
  const named = $derived(
    lots
      .map(lot => {
        const printing = shownPrinting(lot, matched.get(lot.id));
        return {lot, printing, name: printing.name};
      })
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
  // How many printings the lots hold, as the core tells printings apart,
  // counted in the core's worker; only the latest count is kept.
  let printingsHeld = $state<number>();
  const countPrintings = latest((printings: Printing[]) =>
    askCollection('countPrintings', printings),
  );
  $effect(() => {
    // The worker is given plain copies: the page's state cannot be sent to it.
    const printings = $state.snapshot(named.map(({printing}) => printing));
    untrack(() => {
      void countPrintings(printings).then(count => {
        if (count !== undefined) {
          printingsHeld = count;
        }
      });
    });
  });
  // Every lot by its id, as the gains name it.
  const lotNames = $derived(
    new Map(
      held.map(lot => [
        lot.id,
        printingName(shownPrinting(lot, matched.get(lot.id))),
      ]),
    ),
  );
  // The card each lot holds, by the lot's id, once it is matched.
  const lotItems = $derived(
    new Map(
      lots.flatMap(({id}) => {
        const item = matched.get(id)?.item_id;
        return item ? [[id, item] as const] : [];
      }),
    ),
  );
  const currencies = $derived(
    currenciesOf(
      lots.map(({id, record}) => {
        const item = matched.get(id)?.item_id;
        const sold = (item && read.prices.get(item)) || [];
        return inMarket(sold, data.vendors, record.market ?? 'paper');
      }),
    ),
  );
  const currency = $derived(
    chosen && currencies.includes(chosen) ? chosen : (currencies[0] ?? 'USD'),
  );
  const valued = $derived(
    data.market
      ? worth(lots, matched, read.prices, data.vendors, currency)
      : undefined,
  );
  const stats = $derived.by(() => {
    const shown: Stat[] = [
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
        value: printingsHeld ?? t('value.unknown'),
      },
      {
        label: t('collection.sets'),
        value: new Set(named.map(({printing}) => printing.set_code)).size,
      },
    ];
    if (valued) {
      shown.push({
        label: t('collection.value'),
        // With no lot priced, the value is unknown, never zero.
        value: amount(
          valued.lots.size > valued.unknown ? valued.total : undefined,
          currency,
        ),
        note: read.reading.size
          ? t('collection.valuing')
          : valued.unknown
            ? t('collection.unpriced', {count: valued.unknown})
            : undefined,
      });
    }
    return shown;
  });
  const standingTone = $derived<Tone>(
    standing?.state === 'erased' || (standing && !standing.reached)
      ? 'warning'
      : standing?.queued
        ? 'info'
        : 'good',
  );

  // Each lot new to the collection is matched to its product once, in the
  // core's worker, an emptied one too, as the gains name it.
  $effect(() => {
    const unmatched = held.filter(lot => !matched.has(lot.id));
    untrack(() => void match(unmatched));
  });

  // Each item new to the collection has its prices read once.
  $effect(() => {
    const items = lots.flatMap(({id}) => matched.get(id)?.item_id ?? []);
    if (data.market) {
      untrack(() => read.read(data.market!, items));
    }
  });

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
    // database is kept in memory, and a price check is lost unless downloaded.
    const leaving = (event: BeforeUnloadEvent) => {
      const unsent = standing?.queued && !standing.kept;
      if (unsent || (!data.account && lots.length && !downloaded)) {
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

  async function match(unmatched: Lot[]) {
    if (data.search && unmatched.length) {
      // The worker is given plain copies: the page's state cannot be sent to it.
      const found = await askCollection(
        'matching',
        data.search,
        $state.snapshot(unmatched),
      );
      for (const {id} of unmatched) {
        matched.set(id, found[id]);
      }
    }
  }

  const reckoned = latest(() =>
    data.account
      ? collectionGains()
      : askCore('ledger_gains', ledgerRows($state.snapshot(ledger))),
  );
  /**
   * Reads the gains again, from the local database's ledger or the tab's,
   * without holding up what a change shows; only the latest answer is kept.
   */
  function reckon() {
    void reckoned().then(answer => {
      if (answer) {
        gains = answer;
      }
    });
  }

  async function refresh(withSync: boolean) {
    if (data.account) {
      if (withSync) {
        standing = await sync();
      }
      [held, imports, importRows, waiting] = await Promise.all([
        rows<LotRecord>('holdings'),
        rows<ImportRecord>('imports'),
        rows<ImportRowRecord>('import_rows'),
        notices(),
      ]);
      reckon();
      if (data.search) {
        void fitRows(data.search);
      }
      loaded = true;
    }
  }

  /** Shows what the local database holds after a change, then sends the change on without waiting. */
  async function changed() {
    await refresh(false);
    void refresh(true);
  }

  /** Reads the cards and printings each import row a person may choose for could be, a game at a time. */
  async function fitRows(release: string) {
    const gameOf = new Map(imports.map(each => [each.id, each.record.game]));
    const fitting = Map.groupBy(
      $state
        .snapshot(importRows)
        .filter(
          row => choosable(row.record) && gameOf.has(row.record.import_id),
        ),
      row => gameOf.get(row.record.import_id)!,
    );
    const read = await Promise.all(
      [...fitting].map(async ([game, each]) => {
        const fits = await askCollection(
          'importFits',
          game,
          release,
          each.map(row => row.record.alternatives ?? []),
        );
        return each.map((row, at) => [row.id, fits[at]] as const);
      }),
    );
    importFits = Object.fromEntries(read.flat());
  }

  async function unlocked() {
    open = true;
    stopWatching = watch(() => void refresh(true));
    await refresh(true);
  }

  /**
   * Records transactions: in the local database all together, or none when
   * one cannot be applied, then sent on without waiting for the service; or,
   * signed out, in this tab alone.
   */
  async function record(transactions: Transaction[]): Promise<boolean> {
    if (!data.account) {
      held = applied(held, transactions);
      ledger = [...ledger, ...transactions];
      downloaded = false;
      reckon();
      return true;
    }
    refused = await applyAll(ledgerChanges(transactions));
    if (!refused) {
      await changed();
    }
    return !refused;
  }

  async function bring(game: Game, text: string, how: Reading | 'hand') {
    const made = await askCollection('bring', game, data.search!, text, how);
    if (await record(made.transactions)) {
      const count = made.transactions.length;
      announced =
        how === 'hand'
          ? t('collection.added', {count})
          : t('collection.imported', {count});
      return made.report;
    }
    return undefined;
  }

  /** Adds a line's copies as the printing chosen for it. */
  async function choose(choice: Choice) {
    const saved = await record([choice.transaction]);
    if (saved) {
      announced = t('collection.added', {count: 1});
    }
    return saved;
  }

  /** The first problem a core function's result carries, if any. */
  const problemOf = (result: {
    problems?: Array<{code: string; params?: object}>;
  }): Problem | undefined => {
    const [problem] = result.problems ?? [];
    return problem && {code: problem.code, params: {...problem.params}};
  };

  /** What importing a collection file would do, with nothing kept, or nothing when it is refused. */
  async function previewFile(game: Game, text: string, currency?: string) {
    const result: Imported = await askCollection(
      'previewFile',
      await localDatabase(),
      game,
      data.search!,
      text,
      currency,
    );
    refused = problemOf(result);
    return refused ? undefined : result;
  }

  /** Imports a collection file into the local database, as one transaction the core keeps with each row. */
  async function importFile(
    game: Game,
    text: string,
    name: string,
    currency?: string,
  ) {
    const result: Imported = await askCollection(
      'importFile',
      await localDatabase(),
      game,
      data.search!,
      text,
      name,
      currency,
      now(),
    );
    refused = problemOf(result);
    if (refused) {
      return undefined;
    }
    announced = t('collection.imported', {count: result.matched});
    await changed();
    return result;
  }

  /** Undoes an import, or matches its unsettled rows again, and says so. */
  async function step(
    id: string,
    done: Promise<Imported>,
    said: 'undone' | 'rerun' | 'chosen' | 'corrected',
  ) {
    const result = await done;
    const problem = problemOf(result);
    refusedImport = problem && {id, problem};
    if (!problem) {
      announced = t('collection.imports.done', {said, copies: result.copies});
      await changed();
    }
  }

  async function undo(id: string) {
    await step(
      id,
      askCore('undo_import', await localDatabase(), id, now()),
      'undone',
    );
  }

  async function rerun(id: string, game: string) {
    await step(
      id,
      askCollection(
        'rerunImport',
        await localDatabase(),
        id,
        game,
        data.search!,
        now(),
      ),
      'rerun',
    );
  }

  /**
   * Matches an import's row that fits several cards to the card and printing
   * chosen, or moves a matched row's copies to the printing chosen instead.
   */
  async function settle(row: ImportRowRecord, game: string, fit: Fit) {
    await step(
      row.import_id,
      askCollection(
        'settleImport',
        await localDatabase(),
        game,
        data.search!,
        // The row and the fit are the page's state, which a worker is sent only as plain values.
        {import_id: row.import_id, row: row.row},
        {item_id: fit.item_id, product_id: fit.product_id},
        now(),
      ),
      row.status === 'matched' ? 'corrected' : 'chosen',
    );
  }

  /**
   * Adds copies to a lot or takes them from it, with the money paid or got
   * for them: in the local database by the core, as one ledger transaction it
   * balances against the person's cash, or, signed out, in this tab alone.
   */
  async function counted(lot: Lot, qty: number, paid?: Paid, date?: string) {
    if (!data.account) {
      return record([change(lot.id, qty, paid, date)]);
    }
    const booked = await askCore(
      'count_copies',
      await localDatabase(),
      lot.id,
      qty,
      paid,
      date,
      now(),
    );
    refused = problemOf(booked);
    if (!refused) {
      await changed();
    }
    return !refused;
  }

  /**
   * Moves copies from a lot to the lot of another printing of its card, with
   * the same finish and condition, as a correction the core writes in the
   * ledger with no money: a lot that holds the printing takes them, or one
   * is opened.
   */
  async function move(lot: Lot, copies: number, fit: Fit) {
    const booked = await askCore(
      'move_copies',
      await localDatabase(),
      lot.id,
      copies,
      // The lot and the printing are the page's state, which the worker is sent only as plain values.
      $state.snapshot({...lot.record.holding, printing: fit.printing}),
      now(),
    );
    refused = problemOf(booked);
    if (!refused) {
      announced = t('collection.moved', {
        copies,
        name: fit.printing.name,
        code: printingCode(fit.printing),
      });
      await changed();
    }
    return !refused;
  }

  async function count(lot: Lot, qty: number, paid?: Paid, date?: string) {
    const saved = await counted(lot, qty, paid, date);
    if (saved) {
      announced = t('collection.changed', {
        name: lot.record.holding.printing.name,
        quantity: (lot.quantity ?? 0) + qty,
      });
    }
    return saved;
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

  async function save() {
    // The worker is given plain copies: neither the page's state nor its map can be sent to it.
    const kept = data.account
      ? (await rows<Transaction>('ledger_transactions')).map(row => row.record)
      : $state.snapshot(ledger);
    const file = await askCollection(
      'collectionFile',
      $state.snapshot(lots),
      kept,
    );
    download(file, 'collection.csv', 'text/csv');
    downloaded = true;
  }
</script>

<Head
  title={t('layout.title', {page: t('collection.title')})}
  description={t('collection.description')}
  indexed={false}
/>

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
    {#if working && lots.length}
      <button type="button" class="quiet" onclick={save}>
        <Icon name="data" size={18} />
        {t('collection.export')}
      </button>
    {/if}
  {/snippet}
</PageHeader>

{#if !data.account && !scripts}
  <SignedOut
    icon="collection"
    title={t('collection.signedOut')}
    note={t('collection.nothingSaved')}
  />
{:else if !scripts}
  <EmptyState title={t('collection.needsScripts')} icon="collection" />
{:else if !working && data.account}
  <div class="locked">
    <span class="mark"><Icon name="collection" size={24} /></span>
    <Unlock account={data.account} onunlocked={unlocked} />
  </div>
{:else}
  {#if !data.account}
    <Callout icon="collection">
      <p>{t('collection.signedOut')}</p>
      <p>{t('collection.priceCheck')}</p>
      <p>
        <a class="button" href={resolve('/sign-in')}>{t('signIn.title')}</a>
      </p>
    </Callout>
  {/if}
  {#if standing?.refused}
    <Refusal problem={standing.refused} />
  {/if}
  <p class="visually-hidden" aria-live="polite">{announced}</p>
  {#if standing?.unsent}
    <p><Status tone="info">{t('collection.disagreed')}</Status></p>
  {/if}

  {#if waiting.length}
    <Notices notices={waiting} onkeep={keep} onkeepmine={keepMine} />
  {/if}

  {#if lots.length}
    <Stats {stats} />
  {/if}

  <div class="columns">
    <div>
      {#if lots.length}
        <Lots
          {named}
          values={valued?.lots}
          {currency}
          {currencies}
          oncurrency={value => (chosen = value)}
          onstep={(lot, by) => void count(lot, by)}
        />
      {:else if loaded || !data.account}
        <EmptyState title={t('collection.empty')} icon="collection">
          <p>{t('collection.emptyHelp')}</p>
        </EmptyState>
      {:else}
        <p class="small">{t('collection.loading')}</p>
      {/if}
    </div>

    <div class="side">
      <Adding
        ready={Boolean(data.search)}
        {refused}
        onbring={bring}
        onpreview={data.account ? previewFile : undefined}
        onimport={importFile}
        onchoose={choose}
      />
      {#if data.account && lots.length}
        <Moving
          lots={named.map(({lot}) => lot)}
          names={lotNames}
          items={lotItems}
          onprintings={(lot, item) =>
            askCollection(
              'itemPrintings',
              lot.record.holding.printing.game,
              data.search!,
              item,
              // The lot is the page's state, which the worker is sent only as a plain value.
              $state.snapshot(lot.record.holding.printing),
            )}
          onmove={move}
        />
      {/if}
      {#if lots.length}
        <Recording
          lots={named.map(({lot}) => lot)}
          names={lotNames}
          {currency}
          onrecord={count}
        />
      {/if}
    </div>
  </div>

  {#if gains && held.length}
    <Gains {gains} names={lotNames} />
  {/if}
  {#if data.account && imports.length}
    <Imports
      {imports}
      rows={importRows}
      refused={refusedImport}
      onundo={id => void undo(id)}
      onrerun={(id, game) => void rerun(id, game)}
      fits={importFits}
      onchoose={(row, game, fit) => void settle(row, game, fit)}
    />
  {/if}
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

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 22rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  .side {
    display: grid;
    gap: var(--space-3);
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
