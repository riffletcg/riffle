<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Counter from '#lib/components/Counter.svelte';
  import Head from '#lib/components/Head.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Unlock from '#lib/components/Unlock.svelte';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {loadCore, type Core} from '#lib/core.ts';
  import {download} from '#lib/download.ts';
  import {games, type Game} from '#lib/games.ts';
  import {compare, curve, kinds, recount, type Kind} from '#lib/lists.ts';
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
  const verdictWords: Record<Check['verdict'], MessageKey> = {
    legal: 'lists.verdict.legal',
    not_legal: 'lists.verdict.not_legal',
    not_checked: 'lists.verdict.not_checked',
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
  // How many cards a game's opening hand holds, and the field its curve counts.
  const hands: Record<Game, {hand: number; field: string; label: MessageKey}> =
    {
      mtg: {hand: 7, field: 'mana_value', label: 'card.mtg.mana_value'},
      fab: {hand: 4, field: 'cost', label: 'card.fab.cost'},
    };

  let core = $state<Core>();
  let catalog = $state<SearchData>();
  let game = $state<Game>('mtg');
  let kind = $state<Kind>('deck');
  let format = $state('');
  let market = $state('paper');
  let name = $state('');
  let text = $state('');
  let formatDocument = $state<string>();
  let group = $state(groups.mtg);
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
  const counted = $derived(
    curve(resolved?.entries ?? [], items, hands[game].field),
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
    const seen = core.cards_seen(hands[game].hand, turn, onThePlay);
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

<h1>{t('lists.title')}</h1>
<p>{t('lists.intro')}</p>
<noscript><p>{t('lists.needsScripts')}</p></noscript>

<form class="settings" onsubmit={event => event.preventDefault()}>
  <label for="game">{t('collection.game')}</label>
  <select id="game" bind:value={game} onchange={chooseGame}>
    {#each Object.keys(games) as each (each)}
      <option value={each}>{t(games[each as Game].name)}</option>
    {/each}
  </select>
  <label for="kind">{t('lists.kind')}</label>
  <select id="kind" bind:value={kind}>
    {#each kinds as each (each)}
      <option value={each}>{t(kindWords[each])}</option>
    {/each}
  </select>
  <label for="format">{t('lists.format')}</label>
  <select id="format" bind:value={format}>
    <option value="">{t('lists.noFormat')}</option>
    {#each data.formats[game] ?? [] as each (each)}
      <option value={each}>{each}</option>
    {/each}
  </select>
  <label for="name">{t('lists.name')}</label>
  <input id="name" autocomplete="off" bind:value={name} />
  <label for="text">{t('lists.text')}</label>
  <p id="text-help" class="small">{t('lists.textHelp')}</p>
  <textarea
    id="text"
    aria-describedby="text-help"
    bind:value={text}
    oninput={() => (kept = false)}
    spellcheck="false"></textarea>
</form>

<p class="visually-hidden" aria-live="polite">{announced}</p>

<h2>{t('lists.check')}</h2>
<p role="status" class="verdict">
  {#if !core || !catalog}
    {t('lists.loading')}
  {:else if !format}
    {t('lists.cards', {count: total})}
  {:else if check}
    {t(verdictWords[check.verdict])} {t('lists.cards', {count: total})}
  {/if}
</p>

{#if problems.length}
  <ul class="problems">
    {#each problems as problem, at (at)}
      {@const line = lineOf(problem.path)}
      <li>
        {#if line}
          <span class="small">{t('lists.line', {line})}</span>
        {/if}
        {problem.severity === 'error' ? t('lists.error') : t('lists.warning')}
        {coreText(problem.code, problem.params)}
      </li>
    {/each}
  </ul>
{/if}

{#if resolved?.entries.length}
  <h2 id="entries">{t('lists.entries')}</h2>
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
                <span class="small">{t('lists.unmatched')}</span>
              {/if}
            </th>
            <td>{entry.section}</td>
            <td>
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

  <h2 id="curve">{t('lists.curve')}</h2>
  {#if counted.length}
    <Scrolling labelledby="curve">
      <table aria-labelledby="curve">
        <thead>
          <tr>
            <th scope="col" class="number">{t(hands[game].label)}</th>
            <th scope="col" class="number">{t('lists.count')}</th>
          </tr>
        </thead>
        <tbody>
          {#each counted as row (row.value)}
            <tr>
              <td class="number">{row.value}</td><td class="number">
                {row.count}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p>{t('value.unknown')}</p>
  {/if}

  <h2 id="odds">{t('lists.odds')}</h2>
  <form
    class="odds"
    aria-labelledby="odds"
    onsubmit={event => event.preventDefault()}
  >
    <label for="group">{t('lists.group')}</label>
    <input
      id="group"
      autocomplete="off"
      spellcheck="false"
      bind:value={group}
    />
    <label for="at-least">{t('lists.atLeast')}</label>
    <input
      id="at-least"
      type="number"
      min="0"
      max={total}
      bind:value={atLeast}
    />
    <label for="turn">{t('lists.turn')}</label>
    <input id="turn" type="number" min="0" max="30" bind:value={turn} />
    <label>
      <input type="checkbox" bind:checked={onThePlay} />
      {t('lists.onThePlay')}
    </label>
  </form>
  <p role="status">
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

  <h2>{t('lists.keep')}</h2>
  <p>{t('lists.keepExplain')}</p>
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
{/if}

<h2>{t('lists.saving')}</h2>
{#if !data.account}
  <p>
    {t('lists.signedOut')} <a href={resolve('/sign-in')}>{t('lists.signIn')}</a>
  </p>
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
    <ol aria-labelledby="history">
      {#each versions as version (version.id)}
        <li>
          {t('lists.version', {saved: new Date(version.record.saved_at)})}
          {#if version.current}<strong>{t('lists.current')}</strong>{/if}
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
        <label for="left">{t('lists.from')}</label>
        <select id="left" bind:value={left}>
          {#each versions as version (version.id)}<option value={version.id}>
              {t('lists.version', {saved: new Date(version.record.saved_at)})}
            </option>{/each}
        </select>
        <label for="right">{t('lists.to')}</label>
        <select id="right" bind:value={right}>
          {#each versions as version (version.id)}<option value={version.id}>
              {t('lists.version', {saved: new Date(version.record.saved_at)})}
            </option>{/each}
        </select>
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
      <p>
        <input
          id="share"
          type="checkbox"
          name="share"
          value="yes"
          required
          aria-describedby="submit-help"
        />
        <label for="share">
          {t('events.shareVersion', {
            saved: new Date(shared.record.saved_at),
          })}
        </label>
      </p>
      <button>{t('events.submit')}</button>
    </form>
  {/if}
  {#if lists.length}
    <h3>{t('lists.saved.heading')}</h3>
    <ul>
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

<style>
  .verdict {
    font-weight: bold;
  }
</style>
