<script lang="ts">
  import {page} from '$app/state';
  import {onMount} from 'svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Coverage from '#lib/components/Coverage.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import type {ListData} from '#lib/catalog.ts';
  import {askWorker} from '#lib/core.ts';
  import {games as named} from '#lib/games.ts';
  import {behavioursOf, catalogOf} from '#lib/playtest/definition.ts';
  import {fetchDocuments, readReleases} from '#lib/playtest/releases.ts';
  import {refusalOf} from '#lib/playtest/results.ts';
  import {
    given,
    isPlayed,
    played,
    type Answer,
    type Coverage as Covered,
    type Played,
    type Versions,
  } from '#lib/playtest/types.ts';
  import {startEngine} from '#lib/playtest/worker.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import ExperimentPanel from './ExperimentPanel.svelte';
  import GamePanel from './GamePanel.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const unreadable: Problem = {code: 'site.releases_unreadable', params: {}};

  let game = $state<Played>(
    isPlayed(page.state.game) ? page.state.game : played[0],
  );
  let list = $state(page.state.list ?? '');
  let opponent = $state('');
  // Whether this browser can run the engine in a worker, once the page has looked.
  let workers = $state<boolean>();
  let search = $state<ListData>();
  let versions = $state<Versions>();
  let ready = $state(false);
  let problem = $state<Problem>();
  let mine = $state<Covered>();
  let theirs = $state<Covered>();
  // The releases the server paired; their documents are fetched as lists need them.
  const releases = $derived(data.releases && readReleases(data.releases));
  // The engine for coverage and games; its worker starts at the first call.
  const engine = startEngine();

  onMount(() => {
    workers = typeof Worker !== 'undefined';
    return () => engine.stop();
  });

  // The engine is large, so it is started only once a list is written or a
  // game is replayed, and a page opened only to read costs nothing more.
  let begun = $state(false);
  let loading: Promise<void> | undefined;

  /** Starts the engine, once; it never fails, but says why it could not. */
  function begin(): Promise<void> {
    begun = true;
    loading ??= load();
    return loading;
  }

  $effect(() => {
    if (workers && (list.trim() || opponent.trim())) {
      void begin();
    }
  });

  async function load() {
    try {
      const read = await engine.ask('version');
      if (given(read, 'policies')) {
        versions = read;
        ready = Boolean(releases);
      } else {
        problem = shown(read.problems[0]);
      }
    } catch {
      problem = unreadable;
    }
  }

  // The search tables are the game's, read again when another game is chosen,
  // and what was worked out for the last game's lists is put away.
  $effect(() => {
    const wanted = game;
    if (begun && data.search) {
      search = undefined;
      mine = theirs = undefined;
      void askWorker('listData', wanted, data.search).then(read => {
        if (game === wanted) {
          search = read;
        }
      });
    }
  });

  /** The catalog's items a list's lines name, as the core's worker matches them. */
  async function itemsOf(text: string): Promise<string[]> {
    const {resolved} = await askWorker(
      'readList',
      search!.game,
      search!.release,
      text,
    );
    return resolved.entries.flatMap(entry =>
      entry.item_id ? [entry.item_id] : [],
    );
  }

  const nameOf = (item: string) => search?.itemNames.get(item) ?? item;

  /** The problem to show for one the engine gave, with its cards by name. */
  const shown = (given: Problem) => refusalOf(given, nameOf, game);

  /** Asks the engine what it can play of a list, fetching its cards' behaviours first. */
  async function coverageOf(text: string): Promise<Answer<Covered>> {
    await fetchDocuments(releases!, await itemsOf(text));
    return engine.ask(
      'coverage',
      text,
      catalogOf(releases!.catalog, search!),
      JSON.stringify(behavioursOf(releases!, game)),
    );
  }

  // Coverage follows the lists as they are written, a moment after typing stops.
  let asked = 0;
  $effect(() => {
    const texts = [list, opponent];
    const question = ++asked;
    if (!ready || !search) {
      return;
    }
    const wait = setTimeout(async () => {
      const answers = await Promise.all(texts.map(coverageOf)).catch(
        () => undefined,
      );
      if (question === asked) {
        const [a, b] = answers ?? [];
        const refused = answers?.find(answer => !given(answer, 'cards'));
        problem = answers ? refused && shown(refused.problems[0]) : unreadable;
        mine = a && given(a, 'cards') ? a : undefined;
        theirs = b && given(b, 'cards') ? b : undefined;
      }
    }, 250);
    return () => clearTimeout(wait);
  });

  const refused = $derived(problem ?? data.problem);
</script>

<Head
  title={t('layout.title', {page: t('playtest.title')})}
  description={t('playtest.description')}
/>

<PageHeader title={t('playtest.title')} subtitle={t('playtest.intro')} />
<Callout tone="info" compact><p>{t('playtest.notAClient', {game})}</p></Callout>
<noscript><p>{t('playtest.needsScripts')}</p></noscript>

{#if workers === false}
  <p role="alert">{t('playtest.noWorkers')}</p>
{:else if !releases && !data.problem}
  <p>{t('playtest.noBehaviours')}</p>
{/if}

<p role="status" class="small">
  {#if versions && releases}
    {t('playtest.engineVersion', {
      engine: versions.engine,
      language: versions.language,
      behaviours: releases.behaviours.version,
      catalog: releases.catalog.version,
    })}
  {:else if begun && releases && !refused}
    {t('playtest.loading')}
  {/if}
</p>

<div class="workspace">
  <Panel title={t('playtest.lists')}>
    <form class="lists" onsubmit={event => event.preventDefault()}>
      <label for="game">{t('playtest.gameOf')}</label>
      <select id="game" bind:value={game}>
        {#each played as each (each)}
          <option value={each}>{t(named[each].name)}</option>
        {/each}
      </select>
      <label for="list">{t('playtest.list')}</label>
      <p id="list-help" class="small">{t('playtest.listHelp')}</p>
      <textarea
        id="list"
        aria-describedby="list-help"
        spellcheck="false"
        bind:value={list}></textarea>
      <label for="opponent">{t('playtest.opponent')}</label>
      <p id="opponent-help" class="small">{t('playtest.opponentHelp')}</p>
      <textarea
        id="opponent"
        aria-describedby="opponent-help"
        spellcheck="false"
        bind:value={opponent}></textarea>
    </form>
  </Panel>

  <Panel title={t('playtest.coverage')}>
    <p class="small">{t('playtest.coverageExplain')}</p>
    <!-- Said once typing stops, so a screen reader is not interrupted at each keystroke. -->
    <div role="status">
      {#if refused}
        <Refusal problem={refused} alert={false} />
      {/if}
    </div>
    {#if mine}
      <Coverage id="coverage-list" list={t('playtest.list')} coverage={mine} />
    {:else if !refused}
      <EmptyState title={t('playtest.empty')} icon="cards" />
    {/if}
    {#if theirs && opponent.trim()}
      <Coverage
        id="coverage-opponent"
        list={t('playtest.opponent')}
        coverage={theirs}
      />
    {/if}
  </Panel>
</div>

<div class="playtest">
  <ExperimentPanel
    {game}
    {list}
    {opponent}
    {mine}
    {theirs}
    {releases}
    {search}
    {versions}
    {ready}
    {itemsOf}
    {nameOf}
  />
  <GamePanel
    {game}
    {engine}
    {mine}
    {theirs}
    {releases}
    {ready}
    {workers}
    {begin}
    {nameOf}
  />
</div>

<GameNotice
  {game}
  releases={releases
    ? [
        `catalog/${releases.catalog.version}`,
        `behaviours/${releases.behaviours.version}`,
      ]
    : []}
/>

<style>
  /* On a wide screen the lists are written on the left and checked on the right. */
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

  .lists :is(select, textarea) {
    max-inline-size: none;
  }

  /* Each panel's settings are a grid of fields, some across its whole width. */
  .playtest :global(.settings) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 13rem), 1fr));
    align-items: end;
    gap: 0 var(--space-2);
  }

  .playtest :global(.settings :is(input, select)) {
    max-inline-size: none;
  }

  .playtest :global(.whole) {
    grid-column: 1 / -1;
  }
</style>
