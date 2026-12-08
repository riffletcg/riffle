<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import {onMount} from 'svelte';
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import Counter from '#lib/components/Counter.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Unlock from '#lib/components/Unlock.svelte';
  import Curve from '#lib/components/lists/Curve.svelte';
  import DeckStats from '#lib/components/lists/DeckStats.svelte';
  import {
    mainSection,
    measures,
    sideboardSection,
    summarize,
    typeOf,
  } from '#lib/components/lists/deck.ts';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {loadCore, type Core} from '#lib/core.ts';
  import {download} from '#lib/download.ts';
  import {games, isGame, type Game} from '#lib/games.ts';
  import {compare, kinds, recount, type Kind} from '#lib/lists.ts';
  import {isPlayed} from '#lib/playtest.ts';
  import {
    apply,
    isUnlocked,
    newId,
    rows,
    sync,
    watch,
    type Shown,
    type Standing,
  } from '#lib/saved.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {Check, ResolvedList} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const kindWords: Record<Kind, MessageKey> = {
    deck: 'lists.kind.deck',
    army: 'lists.kind.army',
    cube: 'lists.kind.cube',
  };
  const verdicts: Record<Check['verdict'], {words: MessageKey; tone: Tone}> = {
    legal: {words: 'lists.verdict.legal', tone: 'good'},
    not_legal: {words: 'lists.verdict.not_legal', tone: 'bad'},
    not_checked: {words: 'lists.verdict.not_checked', tone: 'warning'},
  };

  interface SavedVersion {
    list_id: string;
    name: string;
    game: Game;
    kind: Kind;
    format: string;
    text: string;
    parent_version?: string;
    saved_at: string;
  }

  // A group of cards whose odds are asked for, by default, in each game.
  const groups: Record<Game, string> = {mtg: 't:land', fab: 'pitch=3'};
  // How many cards a game's opening hand holds.
  const hands: Record<Game, number> = {mtg: 7, fab: 4};

  let core = $state<Core>();
  let catalog = $state<SearchData>();
  // A list handed over by a deck's page arrives with its game.
  const handed = page.state.game;
  const first: Game = handed && isGame(handed) ? handed : 'mtg';
  let game = $state(first);
  let kind = $state<Kind>('deck');
  let format = $state('');
  let market = $state('paper');
  let name = $state('');
  let text = $state(page.state.list ?? '');
  let formatDocument = $state<string>();
  let group = $state(groups[first]);
  let turn = $state(1);
  let atLeast = $state(1);
  let onThePlay = $state(true);
  let open = $state(false);
  let listId = $state<string>();
  let parent = $state<string>();
  let saved = $state<Shown<SavedVersion>[]>([]);
  // The event a list is submitted to, the first still open unless another is chosen.
  let entered = $derived(data.events[0]?.event_id ?? '');
  let left = $state<string>();
  let right = $state<string>();
  let announced = $state('');
  let kept = $state(true);
  let standing = $state<Standing>();
  // Another device's change is taken as soon as the service accepts it.
  let stopWatching = () => {};

  const resolved = $derived<ResolvedList | undefined>(
    core && catalog
      ? core.resolve_list(
          core.parse_list(game, text),
          catalog.listNames,
          catalog.listProducts,
          catalog.release,
        )
      : undefined,
  );
  const items = $derived(catalog?.itemRows ?? new Map());
  const check = $derived<Check | undefined>(
    core && resolved && formatDocument
      ? core.check_list(
          resolved,
          formatDocument,
          [
            ...new Set(
              resolved.entries
                .map(e => e.item_id)
                .filter(id => id !== undefined),
            ),
          ].flatMap(id => (items.has(id) ? [items.get(id)!] : [])),
          market,
          catalog?.release,
        )
      : undefined,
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
  const grouped = $derived.by(() => {
    if (!core || !resolved) {
      return 0;
    }
    const listed = [
      ...new Set(resolved.entries.flatMap(e => (e.item_id ? [e.item_id] : []))),
    ];
    const found = new Set(
      core.search(
        game,
        group,
        listed.flatMap(id => (items.has(id) ? [items.get(id)!] : [])),
      ).ids,
    );
    return resolved.entries.reduce(
      (sum, e) => sum + (e.item_id && found.has(e.item_id) ? e.entry.count : 0),
      0,
    );
  });
  const odds = $derived.by(() => {
    if (!core || !total) {
      return undefined;
    }
    const seen = core.cards_seen(hands[game], turn, onThePlay);
    return core.draw(total, grouped, Math.min(seen, total), atLeast).at_least;
  });
  const versions = $derived(
    saved
      .filter(v => v.record.list_id === listId)
      .sort((a, b) => b.record.saved_at.localeCompare(a.record.saved_at)),
  );
  // The version open in the editor, which is the one submitting shares.
  const shared = $derived(versions.find(v => v.id === parent));
  // One entry for each list this account has saved.
  const lists = $derived([
    ...new Map(saved.map(v => [v.record.list_id, v])).values(),
  ]);
  const differences = $derived.by(() => {
    const a = versions.find(v => v.id === left);
    const b = versions.find(v => v.id === right);
    return core && a && b
      ? compare(
          core.parse_list(game, a.record.text),
          core.parse_list(game, b.record.text),
        )
      : undefined;
  });

  onMount(() => {
    void loadCore().then(loaded => (core = loaded));
    open = data.account ? isUnlocked(data.account) : false;
    if (open) {
      stopWatching = watch(() => void refreshSaved());
      void refreshSaved();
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
    if (data.search) {
      void loadSearchData(game, data.search).then(loaded => (catalog = loaded));
    }
  });

  $effect(() => {
    formatDocument = undefined;
    if (format && data.catalog) {
      void fetch(`/data/catalog/${data.catalog}/formats/${game}/${format}.json`)
        .then(response => (response.ok ? response.text() : undefined))
        .then(document => {
          formatDocument = document;
          const markets = document
            ? (JSON.parse(document).markets as string[])
            : [];
          market = markets.includes(market) ? market : (markets[0] ?? 'paper');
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
    group = groups[game];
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

  function keep(content: string, file: string, type: string) {
    download(content, file, type);
    kept = true;
  }

  async function refreshSaved() {
    standing = await sync();
    saved = await rows<SavedVersion>('list_versions');
  }

  async function save() {
    listId ??= newId();
    const version = newId();
    const problem = await apply(
      'list_versions',
      'new_version',
      {
        list_id: listId,
        name: name || t('lists.untitled'),
        game,
        kind,
        format,
        text,
        ...(parent ? {parent_version: parent} : {}),
        saved_at: new Date().toISOString(),
      },
      version,
    );
    if (!problem) {
      parent = version;
      kept = true;
      announced = t('lists.saved');
      await refreshSaved();
    }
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
  <Panel title={t('lists.write')}>
    <form class="settings" onsubmit={event => event.preventDefault()}>
      <div class="fields">
        <div>
          <label for="game">{t('collection.game')}</label>
          <select id="game" bind:value={game} onchange={chooseGame}>
            {#each Object.keys(games) as each (each)}
              <option value={each}>{t(games[each as Game].name)}</option>
            {/each}
          </select>
        </div>
        <div>
          <label for="kind">{t('lists.kind')}</label>
          <select id="kind" bind:value={kind}>
            {#each kinds as each (each)}
              <option value={each}>{t(kindWords[each])}</option>
            {/each}
          </select>
        </div>
        <div>
          <label for="format">{t('lists.format')}</label>
          <select id="format" bind:value={format}>
            <option value="">{t('lists.noFormat')}</option>
            {#each data.formats[game] ?? [] as each (each.id)}
              <option value={each.id}>{each.name}</option>
            {/each}
          </select>
        </div>
        <div>
          <label for="name">{t('lists.name')}</label>
          <input id="name" autocomplete="off" bind:value={name} />
        </div>
      </div>
      <label for="text">{t('lists.text')}</label>
      <p id="text-help" class="small">{t('lists.textHelp')}</p>
      <textarea
        id="text"
        aria-describedby="text-help"
        bind:value={text}
        oninput={() => (kept = false)}
        spellcheck="false"></textarea>
    </form>
  </Panel>

  <div class="checks">
    <Panel title={t('lists.check')}>
      <p role="status" class="verdict">
        {#if !core || !catalog}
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

      <Panel title={t('lists.odds')} id="odds">
        <form
          class="odds"
          aria-labelledby="odds"
          onsubmit={event => event.preventDefault()}
        >
          <div class="group">
            <label for="group">{t('lists.group')}</label>
            <input
              id="group"
              autocomplete="off"
              spellcheck="false"
              bind:value={group}
            />
          </div>
          <div>
            <label for="at-least">{t('lists.atLeast')}</label>
            <input
              id="at-least"
              type="number"
              min="0"
              max={total}
              bind:value={atLeast}
            />
          </div>
          <div>
            <label for="turn">{t('lists.turn')}</label>
            <input id="turn" type="number" min="0" max="30" bind:value={turn} />
          </div>
          <label class="check">
            <input type="checkbox" bind:checked={onThePlay} />
            {t('lists.onThePlay')}
          </label>
        </form>
        <p role="status" class="chance">
          {#if odds}
            {t('lists.chance', {
              group: grouped,
              total,
              atLeast,
              turn,
              percent: odds.value,
              numerator: odds.numerator,
              denominator: odds.denominator,
            })}
          {/if}
        </p>
      </Panel>
    {:else}
      <EmptyState title={t('lists.empty')} icon="lists">
        <p>{t('lists.emptyText')}</p>
      </EmptyState>
    {/if}
  </div>
</div>

{#if resolved?.entries.length}
  <Panel title={t('lists.entries')} id="entries" flush>
    <Scrolling labelledby="entries">
      <table>
        <thead>
          <tr>
            <th scope="col" class="number">{t('lists.count')}</th>
            <th scope="col">{t('set.card')}</th>
            <th scope="col">{t('lists.section')}</th>
            <th scope="col">{t('collection.change')}</th>
          </tr>
        </thead>
        <tbody>
          {#each resolved.entries as { entry, item_id } (entry.line)}
            <tr>
              <td class="number">{entry.count}</td>
              <th scope="row">
                {#if item_id}
                  <a
                    href={resolve('/[game=game]/card/[item]', {
                      game,
                      item: item_id,
                    })}
                  >
                    <bdi>{entry.name}</bdi>
                  </a>
                {:else}
                  <bdi>{entry.name}</bdi>
                  <Badge tone="warning">{t('lists.unmatched')}</Badge>
                {/if}
              </th>
              <td>{entry.section}</td>
              <td class="change">
                <Counter
                  name={entry.name}
                  count={entry.count}
                  removable
                  onchange={by => edit(entry.line, by)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>

  <Panel title={t('lists.keep')}>
    <p class="small">{t('lists.keepExplain')}</p>
    <div class="buttons">
      <button
        type="button"
        onclick={() => keep(text, `${name || 'list'}.txt`, 'text/plain')}
      >
        {t('lists.downloadText')}
      </button>
      <button
        type="button"
        class="quiet"
        onclick={() =>
          core &&
          keep(
            core.list_text_to_json(core.parse_list(game, text)),
            `${name || 'list'}.json`,
            'application/json',
          )}
      >
        {t('lists.downloadJson')}
      </button>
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
    </div>
  </Panel>
{/if}

<Panel title={t('lists.saving')}>
  {#if !data.account}
    <SignedOut icon="lists" title={t('lists.signedOut')} />
  {:else if !open}
    <Unlock
      account={data.account}
      onunlocked={() => {
        open = true;
        stopWatching = watch(() => void refreshSaved());
        void refreshSaved();
      }}
    />
  {:else}
    <button type="button" disabled={!text.trim()} onclick={save}>
      {t('lists.save')}
    </button>
    {#if standing?.state === 'erased'}
      <p>{t('collection.erased')}</p>
    {:else if standing?.queued}
      <p>{t('collection.queued', {queued: standing.queued})}</p>
    {/if}
    {#if standing?.refused}
      <Refusal problem={standing.refused} />
    {/if}
    {#if versions.length}
      <h3 id="history">{t('lists.history', {count: versions.length})}</h3>
      <ol class="versions" aria-labelledby="history">
        {#each versions as version (version.id)}
          <li>
            <span>
              {t('lists.version', {saved: new Date(version.record.saved_at)})}
            </span>
            {#if version.current}<Badge tone="brand">
                {t('lists.current')}
              </Badge>{/if}
            <button
              type="button"
              class="quiet"
              onclick={() => openVersion(version)}
            >
              {t('lists.open')}
            </button>
          </li>
        {/each}
      </ol>
      {#if versions.length > 1}
        <form class="compare" onsubmit={event => event.preventDefault()}>
          <div>
            <label for="left">{t('lists.from')}</label>
            <select id="left" bind:value={left}>
              {#each versions as version (version.id)}<option
                  value={version.id}
                >
                  {t('lists.version', {
                    saved: new Date(version.record.saved_at),
                  })}
                </option>{/each}
            </select>
          </div>
          <div>
            <label for="right">{t('lists.to')}</label>
            <select id="right" bind:value={right}>
              {#each versions as version (version.id)}<option
                  value={version.id}
                >
                  {t('lists.version', {
                    saved: new Date(version.record.saved_at),
                  })}
                </option>{/each}
            </select>
          </div>
        </form>
        {#if differences}
          <ul class="differences">
            {#each differences as difference (difference.section + difference.name)}
              <li>{t('lists.difference', difference)}</li>
            {:else}
              <li>{t('lists.same')}</li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/if}
    {#if shared && data.events.length && data.account}
      <h3 id="submit-heading">{t('events.submitHeading')}</h3>
      <p id="submit-help" class="small">{t('events.submitHelp')}</p>
      <!-- A plain form, so the browser goes on to the event's page and its answer. -->
      <form
        method="post"
        aria-labelledby="submit-heading"
        action={entered &&
          `${resolve('/events/[event]', {event: entered})}?/submit`}
      >
        <input type="hidden" name="list" value={shared.record.list_id} />
        <input type="hidden" name="version" value={shared.id} />
        <input type="hidden" name="text" value={shared.record.text} />
        <label for="event">{t('events.submitTo')}</label>
        <select id="event" bind:value={entered} aria-describedby="submit-help">
          {#each data.events as each (each.event_id)}
            <option value={each.event_id}>{each.name}</option>
          {/each}
        </select>
        <!-- The box's own margin spaces it from its words, so no space starts the label's text. -->
        <label>
          <input
            type="checkbox"
            name="share"
            value="yes"
            required
            aria-describedby="submit-help"
          />{t('events.shareVersion', {
            saved: new Date(shared.record.saved_at),
          })}
        </label>
        <button>{t('events.submit')}</button>
      </form>
    {/if}
    {#if lists.length}
      <h3>{t('lists.saved.heading')}</h3>
      <ul class="buttons mine">
        {#each lists as list (list.record.list_id)}
          <li>
            <button
              type="button"
              class="quiet"
              onclick={() =>
                openVersion(
                  saved.find(
                    v => v.record.list_id === list.record.list_id && v.current,
                  ) ?? list,
                )}
            >
              {list.record.name}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</Panel>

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

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 11rem), 1fr));
    gap: 0 var(--space-2);
  }

  .settings textarea {
    min-block-size: 22rem;
    max-inline-size: none;
  }

  .settings :is(input, select) {
    max-inline-size: none;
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

  .odds {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 var(--space-2);
  }

  .odds .group {
    grid-column: 1 / -1;
  }

  .odds :is(input, select) {
    max-inline-size: none;
  }

  .check {
    grid-column: 1 / -1;
  }

  .chance:not(:empty) {
    margin-block: var(--space-1) 0;
    padding: var(--space-1-5) var(--space-2);
    border-radius: var(--radius-small);
    background: var(--color-tint);
    font-weight: 600;
  }

  .change {
    white-space: nowrap;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .buttons li {
    margin: 0;
  }

  .versions {
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .versions li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding-block: var(--space-1);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .versions span {
    flex: 1 1 auto;
  }

  .compare {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: 0 var(--space-2);
    margin-block-start: var(--space-2);
  }
</style>
