<script lang="ts">
  import {page} from '$app/state';
  import {onMount} from 'svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Coverage from '#lib/components/Coverage.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import EstimateChart, {type Bar} from '#lib/components/EstimateChart.svelte';
  import Game from '#lib/components/Game.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {loadCore, type Core} from '#lib/core.ts';
  import {download} from '#lib/download.ts';
  import {games as named} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {
    behavioursOf,
    catalogOf,
    countsLands,
    deck,
    documentsOf,
    definition,
    given,
    grouped,
    isPlayed,
    played,
    refusalOf,
    replay,
    runInputs,
    startEngine,
    type Answer,
    type Coverage as Covered,
    type Decided,
    type Engine,
    type Estimate,
    type Group,
    type Observation,
    type Pilot,
    type Played,
    type Plays,
    type Ran,
    type Releases,
    type State,
  } from '#lib/playtest.ts';
  import type {Problem} from '#lib/problems.ts';
  import {sha256} from '#lib/sha256.ts';
  import type {Estimate as Interval} from '#lib/statistics.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  interface Versions {
    engine: string;
    language: string;
    policies: Array<{name: string; version: string}>;
  }

  const seedLimit = 2 ** 53;
  const newSeed = () => crypto.getRandomValues(new Uint32Array(1))[0];

  let game = $state<Played>(
    isPlayed(page.state.game) ? page.state.game : 'mtg',
  );
  let list = $state(page.state.list ?? '');
  let opponent = $state('');
  // Whether this browser can run the engine in a worker, once the page has looked.
  let workers = $state<boolean>();
  let search = $state<SearchData>();
  let core = $state<Core>();
  let versions = $state<Versions>();
  // What has been read of the releases; the documents are fetched as lists need them.
  let releases = $state.raw<Releases>();
  let ready = $state(false);
  let problem = $state<Problem>();
  let mine = $state<Covered>();
  let theirs = $state<Covered>();
  // The engine for coverage and games, and the one that runs an experiment,
  // which is stopped to stop the experiment.
  let engine: Engine | undefined;
  let runner: Engine | undefined;

  let kind = $state<'goldfish' | 'matchup'>('goldfish');
  let games = $state(1000);
  let seed = $state(0);
  let turns = $state(10);
  let damage = $state(20);
  let lands = $state(4);
  let cast = $state('');
  const pilots = $state<[Pilot['name'], Pilot['name']]>(['random', 'random']);
  const playouts = $state<[number, number]>([8, 8]);
  let partial = $state(false);
  let running = $state<number>();
  let stopped = $state(false);
  let ran = $state<Ran>();
  let ranProblem = $state<Problem>();

  let against = $state<'nobody' | 'random' | 'search'>('nobody');
  let gameSeed = $state(0);
  let gameTurns = $state(20);
  let observed = $state<Observation>();
  let decided = $state<Decided[]>([]);
  let busy = $state(false);
  let gameProblem = $state<Problem>();

  const lowest = $derived(
    [mine, ...(kind === 'matchup' ? [theirs] : [])].some(
      coverage => coverage?.lowest !== 'tested',
    ),
  );
  const runnable = $derived(
    Boolean(
      mine?.playable && (kind === 'goldfish' || theirs?.playable) && ready,
    ),
  );
  const playable = $derived(
    Boolean(mine?.playable && (against === 'nobody' || theirs?.playable)),
  );
  const castable = $derived(
    [
      ...new Set(
        (mine?.cards ?? []).flatMap(card =>
          card.section === 'main' && card.status ? [card.name] : [],
        ),
      ),
    ].sort(),
  );

  onMount(() => {
    seed = newSeed();
    gameSeed = newSeed();
    workers = typeof Worker !== 'undefined';
    return () => {
      engine?.stop();
      runner?.stop();
    };
  });

  // The engine is large, so it is started only once a list is written or a
  // game is replayed, and a page opened only to read costs nothing more.
  let begun = $state(false);
  let loading: Promise<void> | undefined;

  /** Starts the engine and reads the releases, once. */
  function begin(): Promise<void> {
    begun = true;
    engine ??= startEngine();
    loading ??= load();
    return loading;
  }

  $effect(() => {
    if (workers && (list.trim() || opponent.trim())) {
      void begin();
    }
  });

  /** Reads the engine's versions, the search tables, and the releases' manifests. */
  async function load() {
    const [read, loadedCore, catalogManifest, behavioursManifest] =
      await Promise.all([
        engine!.ask<Versions>('version'),
        loadCore(),
        data.catalog
          ? fetch(`/data/catalog/${data.catalog}/manifest.json`).then(
              response => response.arrayBuffer(),
            )
          : undefined,
        data.behaviours
          ? fetch(`/data/behaviours/${data.behaviours}/manifest.json`).then(
              response => response.text(),
            )
          : undefined,
      ]);
    // The version answer carries no problems field of its own.
    versions = read as unknown as Versions;
    core = loadedCore;
    if (catalogManifest && behavioursManifest && data.catalog) {
      releases = {
        catalog: {
          dataset: 'catalog',
          version: data.catalog,
          manifest_sha256: await sha256(catalogManifest),
        },
        behaviours: {
          version: JSON.parse(behavioursManifest).version,
          manifest: behavioursManifest,
        },
        documents: new Map(),
      };
      ready = true;
    }
  }

  // The search tables are the game's, read again when another game is chosen,
  // and what was worked out for the last game's lists is put away.
  $effect(() => {
    const wanted = game;
    if (begun && data.search) {
      search = undefined;
      mine = theirs = undefined;
      void loadSearchData(wanted, data.search).then(read => {
        if (game === wanted) {
          search = read;
        }
      });
    }
  });

  /** Fetches the behaviour of each item not yet asked about; an item with none has none. */
  async function fetchDocuments(items: string[]) {
    const wanted = items.filter(item => !releases!.documents.has(item));
    const fetched = await Promise.all(
      wanted.map(item =>
        fetch(`/data/behaviours/${data.behaviours}/behaviours/${item}.json`)
          .then(response => (response.ok ? response.text() : null))
          .catch(() => null),
      ),
    );
    wanted.forEach((item, at) => releases!.documents.set(item, fetched[at]));
  }

  /** The catalog's items a list's lines name. */
  function itemsOf(text: string): string[] {
    const resolved = core!.resolve_list(
      core!.parse_list(game, text),
      search!.listNames,
      search!.listProducts,
      search!.release,
    );
    return resolved.entries.flatMap(entry =>
      entry.item_id ? [entry.item_id] : [],
    );
  }

  /** Asks the engine what it can play of a list. */
  async function coverageOf(text: string): Promise<Answer<Covered>> {
    await fetchDocuments(itemsOf(text));
    return engine!.ask<Covered>(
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
    if (!ready || !search || !core || !versions) {
      return;
    }
    const wait = setTimeout(async () => {
      const [a, b] = await Promise.all(texts.map(coverageOf));
      if (question !== asked) {
        return;
      }
      const refused = [a, b].find(answer => !given(answer, 'cards'));
      problem = refused ? shown(refused.problems[0] as Problem) : undefined;
      mine = given(a, 'cards') ? a : undefined;
      theirs = given(b, 'cards') ? b : undefined;
    }, 250);
    return () => clearTimeout(wait);
  });

  async function runExperiment(event: SubmitEvent) {
    event.preventDefault();
    const inputs = runInputs(
      game,
      releases!,
      search!,
      [...itemsOf(list), ...(kind === 'matchup' ? itemsOf(opponent) : [])],
      list,
      kind === 'matchup' ? opponent : undefined,
    );
    const version = (name: Pilot['name']) =>
      versions!.policies.find(policy => policy.name === name)?.version ?? '1';
    const experiment =
      kind === 'goldfish'
        ? {
            kind,
            game,
            games,
            seed,
            turns,
            partial,
            damage,
            ...(countsLands(game) ? {lands} : {}),
            ...(cast ? {cast} : {}),
          }
        : {
            kind,
            game,
            games,
            seed,
            turns,
            partial,
            pilots: pilots.map((name, at) => ({
              name,
              version: version(name),
              playouts: playouts[at],
            })) as [Pilot, Pilot],
          };
    ran = undefined;
    ranProblem = undefined;
    stopped = false;
    running = games;
    runner = startEngine();
    const answer = await runner.ask<Ran>(
      'run',
      definition(experiment, releases!.catalog),
      inputs,
    );
    runner.stop();
    runner = undefined;
    running = undefined;
    if (given(answer, 'estimates')) {
      ran = answer;
    } else {
      ranProblem = shown(answer.problems[0]);
    }
  }

  /** The problem to show for one the engine gave, with its cards by name. */
  function shown(given: Problem): Problem {
    return refusalOf(given, item => search?.itemNames.get(item) ?? item);
  }

  function stop() {
    runner?.stop();
    runner = undefined;
    running = undefined;
    stopped = true;
  }

  /** Words a run's subject, such as `damage>=20` or `cast:Lightning Bolt`. */
  function outcome(subject: string): string {
    const [, what, amount] = /^(damage|lands)>=(\d+)$/.exec(subject) ?? [];
    if (what === 'damage') {
      return t('playtest.outcome.damage', {amount: Number(amount)});
    }
    if (what === 'lands') {
      return t('playtest.outcome.lands', {count: Number(amount)});
    }
    return subject.startsWith('cast:')
      ? t('playtest.outcome.cast', {card: subject.slice('cast:'.length)})
      : subject;
  }

  const won: Record<string, MessageKey> = {
    list: 'playtest.won.list',
    opponent: 'playtest.won.opponent',
    either: 'playtest.won.either',
  };

  /** What one chart of a run shows: its words, and a bar for each estimate. */
  function chart(group: Group): {
    title: string;
    description: string;
    bars: Bar[];
  } {
    const bars = (label: (estimate: Estimate) => string) =>
      group.estimates.map(estimate => ({
        label: label(estimate),
        estimate: interval(estimate),
      }));
    switch (group.statistic) {
      case 'won':
        return {
          title: t('playtest.chart.won.title'),
          description: t('playtest.chart.won.description'),
          bars: bars(estimate =>
            estimate.statistic === 'drawn'
              ? t(won.either)
              : t(won[estimate.subject] ?? won.either),
          ),
        };
      case 'mean_turns':
        return {
          title: t('playtest.chart.turns.title'),
          description: t('playtest.chart.turns.description'),
          bars: bars(() => t('playtest.everyGame')),
        };
      case 'outcome_by_turn':
        return {
          title: t('playtest.chart.byTurn.title', {
            outcome: outcome(group.subject),
          }),
          description: t('playtest.chart.byTurn.description'),
          bars: bars(estimate =>
            t('playtest.turn', {turn: estimate.turn ?? 0}),
          ),
        };
      case 'outcome_mean_turn':
        return {
          title: t('playtest.chart.firstTurn.title'),
          description: t('playtest.chart.firstTurn.description'),
          bars: bars(estimate => outcome(estimate.subject)),
        };
      case 'kept_by_look':
        return {
          title: t('playtest.chart.kept.title'),
          description: t('playtest.chart.kept.description'),
          bars: bars(estimate =>
            t('playtest.look', {look: estimate.turn ?? 0}),
          ),
        };
      default:
        return {
          title: t('playtest.chart.other.title', {statistic: group.statistic}),
          description: t('playtest.chart.other.description'),
          bars: bars(estimate =>
            `${estimate.subject} ${estimate.turn ?? ''}`.trim(),
          ),
        };
    }
  }

  /** An estimate as a chart draws it, with what is unknown as no number. */
  function interval(estimate: Estimate): Interval {
    return {
      n: estimate.n,
      value: estimate.value ?? NaN,
      low: estimate.interval_low ?? NaN,
      high: estimate.interval_high ?? NaN,
      ...(estimate.successes === null ? {} : {successes: estimate.successes}),
      ...(estimate.exact_value === null ? {} : {exact: estimate.exact_value}),
    };
  }

  async function startGame(event: SubmitEvent) {
    event.preventDefault();
    const opposed: Plays | undefined =
      against === 'nobody'
        ? undefined
        : against === 'search'
          ? {policy: 'search', playouts: 8}
          : {policy: 'random'};
    const seats = [
      {deck: deck(mine!), plays: {policy: 'person'} as Plays},
      ...(opposed ? [{deck: deck(theirs!), plays: opposed}] : []),
    ];
    const used = new Set(seats.flatMap(seat => seat.deck.map(e => e.item_id)));
    const table: State['table'] = {
      game,
      seats,
      behaviours: documentsOf(releases!).filter(document =>
        used.has(document.item_id),
      ),
      turns: gameTurns,
      goldfish: !opposed,
    };
    await show(
      () => engine!.ask<Observation>('reset', gameSeed, JSON.stringify(table)),
      [],
    );
  }

  /** Shows where a game stands once the engine has answered, or why it would not. */
  async function show(
    answered: () => Promise<Answer<Observation>>,
    choices: Decided[],
  ) {
    busy = true;
    gameProblem = undefined;
    const answer = await answered();
    busy = false;
    if (given(answer, 'state')) {
      observed = answer;
      decided = choices;
    } else {
      gameProblem = answer.problems[0];
    }
  }

  async function choose(place: number) {
    const now = observed!;
    await show(
      () => engine!.ask<Observation>('step', JSON.stringify(now.state), place),
      [
        ...decided,
        {
          asked: now.asking!.asked,
          chosen: now.asking!.options[place],
          place,
          turn: now.view.turn,
          step: now.view.step,
        },
      ],
    );
  }

  async function replayFile(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0];
    if (!file) {
      return;
    }
    await begin();
    let saved: State;
    try {
      saved = JSON.parse(await file.text());
    } catch {
      gameProblem = {code: 'site.not_a_game', params: {}};
      return;
    }
    if (!saved?.table || !Array.isArray(saved.log)) {
      gameProblem = {code: 'site.not_a_game', params: {}};
      return;
    }
    busy = true;
    const answer = await replay(saved, engine!.ask);
    busy = false;
    if (given(answer, 'observed')) {
      observed = answer.observed;
      decided = answer.decided;
      gameProblem = undefined;
    } else {
      gameProblem = answer.problems[0];
    }
  }
</script>

<Head
  title={t('layout.title', {page: t('playtest.title')})}
  description={t('playtest.description')}
/>

<PageHeader title={t('playtest.title')} subtitle={t('playtest.intro')} />
<Callout tone="info" compact><p>{t('playtest.notAClient')}</p></Callout>
<noscript><p>{t('playtest.needsScripts')}</p></noscript>

{#if workers === false}
  <p role="alert">{t('playtest.noWorkers')}</p>
{:else if !data.behaviours}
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
  {:else if begun && data.behaviours}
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
    {#if problem}
      <Refusal {problem} />
    {/if}
    {#if mine}
      <Coverage id="coverage-list" list={t('playtest.list')} coverage={mine} />
    {:else if !problem}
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

<Panel title={t('playtest.experiments')}>
  <p class="small">{t('playtest.experimentsExplain')}</p>
  <form class="experiment" onsubmit={runExperiment}>
    <fieldset class="whole">
      <legend>{t('playtest.kind')}</legend>
      <label>
        <input type="radio" value="goldfish" bind:group={kind} />
        {t('playtest.kind.goldfish')}
      </label>
      <label>
        <input type="radio" value="matchup" bind:group={kind} />
        {t('playtest.kind.matchup')}
      </label>
    </fieldset>
    <div>
      <label for="games">{t('playtest.games')}</label>
      <input id="games" type="number" min="1" max="100000" bind:value={games} />
    </div>
    <div>
      <label for="seed">{t('playtest.seed')}</label>
      <input
        id="seed"
        type="number"
        min="0"
        max={seedLimit - 1}
        bind:value={seed}
      />
    </div>
    <div>
      <label for="turns">{t('playtest.turns')}</label>
      <input id="turns" type="number" min="1" max="100" bind:value={turns} />
    </div>
    {#if kind === 'goldfish'}
      <div>
        <label for="damage">{t('playtest.damage')}</label>
        <input id="damage" type="number" min="1" bind:value={damage} />
      </div>
      {#if countsLands(game)}
        <div>
          <label for="lands">{t('playtest.lands')}</label>
          <input id="lands" type="number" min="1" bind:value={lands} />
        </div>
      {/if}
      <div>
        <label for="cast">{t('playtest.cast')}</label>
        <select id="cast" bind:value={cast}>
          <option value="">{t('playtest.noCard')}</option>
          {#each castable as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      </div>
    {:else}
      {#each [t('playtest.list'), t('playtest.opponent')] as named, at (at)}
        <div>
          <label for="pilot-{at}">{t('playtest.pilot', {list: named})}</label>
          <select id="pilot-{at}" bind:value={pilots[at]}>
            <option value="random">{t('playtest.pilot.random')}</option>
            <option value="search">{t('playtest.pilot.search')}</option>
          </select>
        </div>
        {#if pilots[at] === 'search'}
          <div>
            <label for="playouts-{at}">
              {t('playtest.playouts', {list: named})}
            </label>
            <input
              id="playouts-{at}"
              type="number"
              min="1"
              max="256"
              bind:value={playouts[at]}
            />
          </div>
        {/if}
      {/each}
    {/if}
    <label class="whole">
      <input type="checkbox" bind:checked={partial} />
      {t('playtest.partial')}
    </label>
    <div class="whole">
      {#if running === undefined}
        <button disabled={!runnable || (lowest && !partial)}>
          {t('playtest.run')}
        </button>
      {:else}
        <button type="button" onclick={stop}>{t('playtest.cancel')}</button>
      {/if}
    </div>
  </form>
  {#if ready && !runnable}
    <p class="small">{t('playtest.needsPlayable')}</p>
  {:else if runnable && lowest && !partial}
    <p class="small">{t('playtest.needsTested')}</p>
  {/if}

  <p role="status" class="ran">
    {#if running !== undefined}
      {t('playtest.running', {games: running})}
    {:else if stopped}
      {t('playtest.stopped')}
    {:else if ran}
      {t('playtest.ran', {games: ran.experiment.definition.games})}
      {ran.experiment.exact_checks.passed
        ? t('playtest.exact.passed', {
            checked: ran.experiment.exact_checks.checked,
          })
        : t('playtest.exact.failed', {
            checked: ran.experiment.exact_checks.checked,
            outside: ran.experiment.exact_checks.outside,
          })}
    {/if}
  </p>
  {#if ranProblem}
    <Refusal problem={ranProblem} />
  {/if}
  {#if ran}
    <div class="results-head">
      <h3>{t('playtest.results')}</h3>
      <button
        type="button"
        class="quiet"
        aria-describedby="experiment-help"
        onclick={() =>
          download(
            JSON.stringify(ran!.experiment, null, 2) + '\n',
            'experiment.json',
            'application/json',
          )}
      >
        {t('playtest.downloadExperiment')}
      </button>
    </div>
    <p id="experiment-help" class="small">{t('playtest.experimentHelp')}</p>
    {#if ran.experiment.coverage.items_below.length}
      <p>
        {t('playtest.below', {
          count: ran.experiment.coverage.items_below.length,
          cards: ran.experiment.coverage.items_below
            .map(item => search?.itemNames.get(item.item_id) ?? item.item_id)
            .join(', '),
        })}
      </p>
    {/if}
    <div class="charts">
      {#each grouped(ran.estimates) as group, at (at)}
        {@const shown = chart(group)}
        <EstimateChart
          id="estimates-{at}"
          title={shown.title}
          description={shown.description}
          column={t('playtest.results')}
          counted={t('playtest.games')}
          bars={shown.bars}
          share={group.share}
        />
      {/each}
    </div>
  {/if}
</Panel>

<Panel title={t('playtest.game')}>
  <p class="small">{t('playtest.gameExplain')}</p>
  <form class="game" onsubmit={startGame}>
    <div class="whole">
      <label for="against">{t('playtest.against')}</label>
      <select id="against" bind:value={against}>
        <option value="nobody">{t('playtest.against.nobody')}</option>
        <option value="random">{t('playtest.against.random')}</option>
        <option value="search">{t('playtest.against.search')}</option>
      </select>
    </div>
    <div>
      <label for="game-seed">{t('playtest.gameSeed')}</label>
      <input
        id="game-seed"
        type="number"
        min="0"
        max={seedLimit - 1}
        bind:value={gameSeed}
      />
    </div>
    <div>
      <label for="game-turns">{t('playtest.gameTurns')}</label>
      <input
        id="game-turns"
        type="number"
        min="1"
        max="100"
        bind:value={gameTurns}
      />
    </div>
    <div class="whole">
      <button disabled={!playable || !ready || busy}>
        {t('playtest.start')}
      </button>
      {#if ready && !playable}
        <p class="small">{t('playtest.needsPlayable')}</p>
      {/if}
    </div>
    <div class="whole replay">
      <label for="replay">{t('playtest.replay')}</label>
      <p id="replay-help" class="small">{t('playtest.replayHelp')}</p>
      <input
        id="replay"
        type="file"
        accept="application/json,.json"
        aria-describedby="replay-help"
        disabled={!workers}
        onchange={replayFile}
      />
    </div>
  </form>

  <p role="status">{busy && !observed ? t('playtest.starting') : ''}</p>
  {#if gameProblem}
    <Refusal problem={gameProblem} />
  {/if}
  {#if observed}
    <Game {observed} {decided} {busy} onchoose={choose} />
    <p id="download-help" class="small">{t('playtest.downloadHelp')}</p>
    <button
      type="button"
      class="quiet"
      aria-describedby="download-help"
      onclick={() =>
        download(
          JSON.stringify(observed!.state, null, 2) + '\n',
          `playtest-${observed!.state.seed}.json`,
          'application/json',
        )}
    >
      {t('playtest.download')}
    </button>
  {/if}
</Panel>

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

  .experiment,
  .game {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 13rem), 1fr));
    align-items: end;
    gap: 0 var(--space-2);
  }

  .experiment :is(input, select),
  .game :is(input, select) {
    max-inline-size: none;
  }

  .whole {
    grid-column: 1 / -1;
  }

  .replay {
    margin-block-start: var(--space-3);
  }

  .ran:not(:empty) {
    margin-block-start: var(--space-2);
    font-weight: 600;
  }

  .results-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-2);
    margin-block-start: var(--space-3);
  }

  .results-head h3 {
    margin: 0;
  }

  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 30rem), 1fr));
    align-items: start;
    gap: 0 var(--space-3);
  }
</style>
