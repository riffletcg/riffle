<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import {onMount} from 'svelte';
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Curve from '#lib/components/lists/Curve.svelte';
  import DeckStats from '#lib/components/lists/DeckStats.svelte';
  import Editor from '#lib/components/lists/Editor.svelte';
  import Entries from '#lib/components/lists/Entries.svelte';
  import Finishing from '#lib/components/lists/Finishing.svelte';
  import Keep from '#lib/components/lists/Keep.svelte';
  import Odds from '#lib/components/lists/Odds.svelte';
  import Saving from '#lib/components/lists/Saving.svelte';
  import type {LotRecord} from '#lib/collection.ts';
  import {askWorker} from '#lib/core.ts';
  import {
    mainSection,
    measures,
    sideboardSection,
    summarize,
    typeOf,
  } from '#lib/deck.ts';
  import {isGame, type Game} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {
    finish,
    ownFormat,
    ownedCounts,
    recount,
    type Kind,
    type ListRow,
    type ReadList,
    type SavedVersion,
    type Visibility,
  } from '#lib/lists.ts';
  import {isPlayed} from '#lib/playtest/types.ts';
  import {
    applyAll,
    isUnlocked,
    newId,
    rows,
    sync,
    watch,
    type Change,
    type Shown,
    type Standing,
  } from '#lib/saved.ts';
  import {latest} from '#lib/worker.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {Check} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const verdicts: Record<Check['verdict'], {words: MessageKey; tone: Tone}> = {
    legal: {words: 'lists.verdict.legal', tone: 'good'},
    not_legal: {words: 'lists.verdict.not_legal', tone: 'bad'},
    not_checked: {words: 'lists.verdict.not_checked', tone: 'warning'},
  };

  // The list as the core's worker last read it, over its game's search dataset,
  // kept raw: it is only ever replaced whole, and parts of it go back to the worker.
  let read = $state.raw<ReadList>();
  // The item each of the collection's lots holds, by the lot's id, in the list's game.
  let itemOf = $state<Map<string, string>>();
  // How many cards each saved list of the game lacks, by its version.
  let toBuy = $state<Map<string, number>>(new Map());
  // A list handed over by a deck's page arrives with its game.
  const handed = page.state.game;
  let game = $state<Game>(handed && isGame(handed) ? handed : 'mtg');
  let kind = $state<Kind>('deck');
  let format = $state('');
  let name = $state('');
  let text = $state(page.state.list ?? '');
  let formatDocument = $state<string>();
  // The reader's own format document, which starts as a copy of the format chosen before.
  let ownDocument = $state('');
  let open = $state(false);
  let listId = $state<string>();
  let parent = $state<string>();
  let saved = $state<Shown<SavedVersion>[]>([]);
  let listRows = $state<Shown<ListRow>[]>([]);
  let lots = $state<Shown<LotRecord>[]>([]);
  let announced = $state('');
  let kept = $state(true);
  let standing = $state<Standing>();
  // Another device's change is taken as soon as the service accepts it.
  let stopWatching = () => {};

  const resolved = $derived(read?.resolved);
  const items = $derived(new Map(Object.entries(read?.items ?? {})));
  // The markets the format is played in; a list is checked and priced for the first, paper where it is one.
  const market = $derived.by(() => {
    let markets: string[] = [];
    try {
      markets = formatDocument
        ? (JSON.parse(formatDocument).markets ?? [])
        : [];
    } catch {
      // A format document of the reader's own may not be JSON yet; the core says what is wrong with it.
    }
    return markets.includes('paper') ? 'paper' : (markets[0] ?? 'paper');
  });
  const check = $derived<Check | undefined>(
    formatDocument ? read?.check : undefined,
  );
  const problems = $derived([
    ...(resolved?.problems ?? []),
    ...(check?.problems ?? []),
  ]);
  const total = $derived(
    (resolved?.entries ?? []).reduce((sum, e) => sum + e.entry.count, 0),
  );
  // Each line as a deck's figures count it, from its card's type and value.
  const counted = $derived(
    (resolved?.entries ?? []).map(({entry, item_id}) => {
      const fields = item_id ? items.get(item_id)?.fields : undefined;
      const value = fields?.[measures[game].field];
      return {
        section: entry.section,
        count: entry.count,
        type: typeOf(game, String(fields?.type ?? '')),
        value: typeof value === 'number' ? value : undefined,
      };
    }),
  );
  const summary = $derived(
    summarize(counted.filter(line => line.section === mainSection)),
  );
  const sideboard = $derived(
    counted.some(line => line.section === sideboardSection)
      ? counted
          .filter(line => line.section === sideboardSection)
          .reduce((sum, line) => sum + line.count, 0)
      : undefined,
  );
  // The copies of each item the collection holds for the list's market, once this tab can read it.
  const owned = $derived(
    open && itemOf ? ownedCounts(lots, itemOf, market) : undefined,
  );
  const versions = $derived(
    saved
      .filter(v => v.record.list_id === listId)
      .sort((a, b) => b.record.saved_at.localeCompare(a.record.saved_at)),
  );
  // The version open in the editor, which is the one submitting shares.
  const shared = $derived(versions.find(v => v.id === parent));
  const row = $derived(listRows.find(each => each.id === listId)?.record);
  // Each list this account has saved, at its current version, with what it
  // lacks where the list is of the game whose cards are loaded: those first,
  // the fewest cards to buy at the top.
  const current = $derived(
    [...new Set(saved.map(v => v.record.list_id))].map(
      id =>
        saved.find(v => v.record.list_id === id && v.current) ??
        saved.find(v => v.record.list_id === id)!,
    ),
  );
  const lists = $derived(
    current
      .map(version => ({version, toBuy: toBuy.get(version.id)}))
      .sort(
        (a, b) =>
          (a.toBuy ?? Infinity) - (b.toBuy ?? Infinity) ||
          a.version.record.name.localeCompare(b.version.record.name),
      ),
  );

  // Each answer of the worker is kept only if it answers the latest question.
  const readLatest = latest(readOne);
  const itemsLatest = latest((held: Array<Shown<LotRecord>>) =>
    askWorker('itemsOf', game, data.search!, held),
  );
  const lackingLatest = latest(lacking);

  /** Asks the core's worker to read one list's text in the open game. */
  function readOne(text: string, document?: string) {
    return askWorker(
      'readList',
      game,
      data.search!,
      text,
      document === undefined ? undefined : {document, market},
    );
  }

  /** How many cards each saved list of the open game lacks from the collection. */
  async function lacking(collection: Map<string, number>) {
    const mine = current.filter(version => version.record.game === game);
    const each = await Promise.all(
      mine.map(version => readOne(version.record.text)),
    );
    return new Map(
      mine.map((version, at) => [
        version.id,
        finish(each[at].resolved.entries, collection, new Map(), '').lacking,
      ]),
    );
  }

  $effect(() => {
    if (data.search) {
      void readLatest(text, formatDocument).then(answer => {
        read = answer ?? read;
      });
    }
  });

  $effect(() => {
    if (open && data.search) {
      // The worker is given plain copies: the page's state cannot be sent to it.
      void itemsLatest($state.snapshot(lots)).then(answer => {
        itemOf = answer ?? itemOf;
      });
    }
  });

  $effect(() => {
    if (owned) {
      void lackingLatest(owned).then(answer => {
        toBuy = answer ?? toBuy;
      });
    }
  });

  onMount(() => {
    open = data.account ? isUnlocked(data.account) : false;
    if (open) {
      unlocked();
    }
    // Work that is neither saved nor downloaded is offered for download before it is lost.
    const leaving = (event: BeforeUnloadEvent) => {
      if (text.trim() && !kept) {
        event.preventDefault();
      }
    };
    addEventListener('beforeunload', leaving);
    return () => {
      stopWatching();
      removeEventListener('beforeunload', leaving);
    };
  });

  $effect(() => {
    if (format === ownFormat) {
      formatDocument = ownDocument;
      return;
    }
    formatDocument = undefined;
    if (format && data.catalog) {
      void fetch(`/data/catalog/${data.catalog}/formats/${game}/${format}.json`)
        .then(response => (response.ok ? response.text() : undefined))
        .then(document => {
          formatDocument = document;
          ownDocument = document ?? ownDocument;
        });
    }
  });

  /** The line of the text a problem's path points to, when it points to one. */
  function lineOf(path: string): number | undefined {
    const [, kind, at] = path.split('/');
    if (kind === 'lines') {
      return Number(at);
    }
    return kind === 'entries'
      ? resolved?.entries[Number(at)]?.entry.line
      : undefined;
  }

  function chooseGame() {
    format = '';
  }

  function edit(line: number, by: number) {
    const entry = resolved?.entries.find(e => e.entry.line === line)?.entry;
    if (entry) {
      text = recount(text, entry, by);
      kept = false;
      announced = t('lists.recounted', {
        name: entry.name,
        count: Math.max(0, entry.count + by),
      });
    }
  }

  function unlocked() {
    open = true;
    stopWatching = watch(() => void refreshSaved());
    void refreshSaved();
  }

  async function refreshSaved() {
    standing = await sync();
    [saved, listRows, lots] = await Promise.all([
      rows<SavedVersion>('list_versions'),
      rows<ListRow>('lists'),
      rows<LotRecord>('holdings'),
    ]);
  }

  /**
   * The change that keeps what others may read of the open list: made with
   * its first version, and changed as its name, kind, format, or sharing
   * changes; none when nothing changed.
   */
  function rowChanges(fields: Partial<ListRow>): Change[] {
    if (!row) {
      const made = {visibility: 'private', ...listFields(), ...fields};
      return [
        {entity: 'lists', operation: 'create', fields: made, row_id: listId},
      ];
    }
    const changed = Object.entries(fields).filter(
      ([field, value]) => row[field as keyof ListRow] !== value,
    );
    return changed.length
      ? [
          {
            entity: 'lists',
            operation: 'set_fields',
            fields: Object.fromEntries(changed),
            row_id: listId,
          },
        ]
      : [];
  }

  function listFields() {
    return {
      name: name || t('lists.untitled'),
      game,
      kind,
      // A format of the reader's own is not one the service knows by a code.
      format: format === ownFormat ? '' : format,
    };
  }

  /** Saves a new version of the open list, with what its row keeps, as one change. */
  async function save() {
    listId ??= newId();
    const version = newId();
    const problem = await applyAll([
      {
        entity: 'list_versions',
        operation: 'new_version',
        fields: {
          list_id: listId,
          ...listFields(),
          text,
          ...(parent ? {parent_version: parent} : {}),
          saved_at: new Date().toISOString(),
        },
        row_id: version,
      },
      ...rowChanges(listFields()),
    ]);
    if (!problem) {
      parent = version;
      kept = true;
      announced = t('lists.saved');
      await refreshSaved();
    }
  }

  async function share(visibility: Visibility, group?: string) {
    // A list is shared with a group only while its visibility says so.
    const changes = rowChanges({visibility, group_id: group ?? null});
    const problem = changes.length ? await applyAll(changes) : undefined;
    if (!problem) {
      await refreshSaved();
    }
    return problem;
  }

  function openVersion(version: Shown<SavedVersion>) {
    ({list_id: listId, name, game, kind, format, text} = version.record);
    parent = version.id;
    kept = true;
  }
</script>

<Head
  title={t('layout.title', {page: t('lists.title')})}
  description={t('lists.description')}
/>

<PageHeader title={t('lists.title')} subtitle={t('lists.intro')} />
<noscript><p>{t('lists.needsScripts')}</p></noscript>

<p class="visually-hidden" aria-live="polite">{announced}</p>

<div class="workspace">
  <Editor
    bind:game
    bind:kind
    bind:format
    bind:name
    bind:text
    bind:document={ownDocument}
    formats={data.formats}
    onchoosegame={chooseGame}
    onedit={() => (kept = false)}
  />

  <div class="checks">
    <Panel title={t('lists.check')}>
      <p role="status" class="verdict">
        {#if !read}
          {t('lists.loading')}
        {:else if !format}
          {t('lists.cards', {count: total})}
        {:else if check}
          <Badge tone={verdicts[check.verdict].tone}>
            {t(verdicts[check.verdict].words)}
          </Badge>
          {t('lists.cards', {count: total})}
        {/if}
      </p>
      {#if summary.cards}
        <DeckStats {game} {summary} {sideboard} />
      {/if}
      {#if problems.length}
        <ul class="problems">
          {#each problems as problem, at (at)}
            {@const line = lineOf(problem.path)}
            <li>
              {#if line}
                <span class="small">{t('lists.line', {line})}</span>
              {/if}
              {#if problem.severity === 'error'}
                <Badge tone="bad">{t('lists.error')}</Badge>
              {:else}
                <Badge tone="warning">{t('lists.warning')}</Badge>
              {/if}
              {coreText(problem.code, problem.params)}
            </li>
          {/each}
        </ul>
      {/if}
    </Panel>

    {#if resolved?.entries.length}
      <Panel title={t('lists.curve')}>
        {#if summary.curve.length}
          <Curve
            label={t('lists.curve')}
            field={t(measures[game].label)}
            columns={summary.curve}
          />
          {#if summary.lands}
            <p class="small note">{t('deck.noLands')}</p>
          {/if}
        {:else}
          <p class="small">{t('value.unknown')}</p>
        {/if}
      </Panel>

      {#key game}
        <Odds {game} entries={resolved.entries} {items} />
      {/key}
    {:else}
      <EmptyState title={t('lists.empty')} icon="lists">
        <p>{t('lists.emptyText')}</p>
      </EmptyState>
    {/if}
  </div>
</div>

{#if read && resolved?.entries.length}
  <Entries {game} entries={resolved.entries} onchange={edit} />

  <Finishing
    entries={resolved.entries}
    {owned}
    release={data.market}
    {market}
    vendors={data.vendors}
  />

  <Keep
    {game}
    parsed={read.parsed}
    {kind}
    {name}
    {text}
    entries={resolved.entries}
    {items}
    onkept={() => (kept = true)}
  >
    {#if isPlayed(game)}
      <button
        type="button"
        class="quiet"
        onclick={() =>
          goto(resolve('/lists/playtest'), {state: {list: text, game}})}
      >
        {t('lists.playtest')}
      </button>
    {/if}
  </Keep>
{/if}

<Saving
  account={data.account}
  {open}
  {standing}
  {text}
  {listId}
  {versions}
  {shared}
  {lists}
  {row}
  groups={data.groups}
  events={data.events}
  answer={form}
  onunlocked={unlocked}
  onsave={save}
  onopen={openVersion}
  onshare={share}
/>

<style>
  /* On a wide screen the list is written on the left and checked on the right. */
  .workspace {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0 var(--space-3);
  }

  @media (width >= 64rem) {
    .workspace {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: start;
    }
  }

  .verdict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    font-weight: 650;
  }

  .problems {
    max-inline-size: none;
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
    font-size: var(--size-small);
  }

  .problems li {
    padding-block: var(--space-1);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .note {
    margin-block: var(--space-1-5) 0;
  }
</style>
