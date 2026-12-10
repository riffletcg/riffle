<!-- The playtest page's game: one played against the engine a decision at a time, downloaded, and replayed. -->
<script lang="ts">
  import {onMount} from 'svelte';
  import Game, {overWords, whereWords} from '#lib/components/Game.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {download} from '#lib/download.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {
    deck,
    documentsOf,
    seatPolicies,
    searches,
  } from '#lib/playtest/definition.ts';
  import {refusalOf} from '#lib/playtest/results.ts';
  import {
    given,
    type Answer,
    type Coverage,
    type Decided,
    type Observation,
    type Played,
    type Plays,
    type Releases,
    type State,
  } from '#lib/playtest/types.ts';
  import {
    decision,
    replay,
    savedGame,
    type Engine,
  } from '#lib/playtest/worker.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import {newSeed, seedLimit} from './seeds.ts';

  interface Props {
    game: Played;
    engine: Engine;
    /** What the engine can play of each list, once it has said. */
    mine?: Coverage;
    theirs?: Coverage;
    releases?: Releases;
    /** Whether the engine and the releases are read. */
    ready: boolean;
    /** Whether this browser can run the engine in a worker, once the page has looked. */
    workers?: boolean;
    /** Starts the engine and reads the releases, once. */
    begin: () => Promise<void>;
    /** A card's name, by its item. */
    nameOf: (item: string) => string;
  }

  const {
    game,
    engine,
    mine,
    theirs,
    releases,
    ready,
    workers,
    begin,
    nameOf,
  }: Props = $props();

  let against = $state('nobody');
  let seed = $state(0);
  let turns = $state(20);
  let observed = $state<Observation>();
  let decided = $state<Decided[]>([]);
  let busy = $state(false);
  let refused = $state<Problem>();

  onMount(() => {
    seed = newSeed();
  });

  const playable = $derived(
    Boolean(mine?.playable && (against === 'nobody' || theirs?.playable)),
  );
  // What a screen reader hears of the game; the region is always there, so
  // the first thing it says is heard.
  const standing = $derived(
    observed
      ? observed.over
        ? overWords(observed)
        : whereWords(observed)
      : busy
        ? t('playtest.starting')
        : '',
  );
  const againstWords: Record<string, MessageKey | undefined> = {
    nobody: 'playtest.against.nobody',
    random: 'playtest.against.random',
    search: 'playtest.against.search',
    ismcts: 'playtest.against.ismcts',
  };

  async function startGame(event: SubmitEvent) {
    event.preventDefault();
    const opposed: Plays | undefined =
      against === 'nobody'
        ? undefined
        : {policy: against, ...(searches(against) ? {playouts: 8} : {})};
    const seats = [
      {deck: deck(mine!, game), plays: {policy: 'person'}},
      ...(opposed ? [{deck: deck(theirs!, game), plays: opposed}] : []),
    ];
    const used = new Set(seats.flatMap(seat => seat.deck.map(e => e.item_id)));
    const table: State['table'] = {
      game,
      seats,
      behaviours: documentsOf(releases!).filter(document =>
        used.has(document.item_id),
      ),
      turns,
      goldfish: !opposed,
    };
    await show(async () =>
      after(await engine.ask('reset', seed, JSON.stringify(table)), []),
    );
  }

  /** A reset's or a step's answer, with the person's choices that led to it. */
  const after = (
    answer: Answer<Observation>,
    choices: Decided[],
  ): Answer<{observed: Observation; decided: Decided[]}> =>
    given(answer, 'state')
      ? {observed: answer, decided: choices, problems: []}
      : answer;

  /** Shows where a game stands once the engine has answered, or why it would not. */
  async function show(
    answered: () => Promise<
      Answer<{observed: Observation; decided: Decided[]}>
    >,
  ) {
    busy = true;
    refused = undefined;
    const answer = await answered();
    busy = false;
    if (given(answer, 'observed')) {
      observed = answer.observed;
      decided = answer.decided;
    } else {
      refused = refusalOf(answer.problems[0], nameOf, game);
    }
  }

  async function choose(place: number) {
    const now = observed!;
    await show(async () =>
      after(await engine.ask('step', JSON.stringify(now.state), place), [
        ...decided,
        decision(now, place),
      ]),
    );
  }

  async function replayFile(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0];
    if (file) {
      await begin();
      const saved = savedGame(await file.text());
      if (saved) {
        await show(() => replay(saved, engine.ask));
      } else {
        refused = {code: 'site.not_a_game', params: {}};
      }
    }
  }
</script>

<Panel title={t('playtest.game')}>
  <p class="small">{t('playtest.gameExplain')}</p>
  <form class="settings" onsubmit={startGame}>
    <div class="whole">
      <label for="against">{t('playtest.against')}</label>
      <select id="against" bind:value={against}>
        {#each ['nobody', ...seatPolicies] as each (each)}
          <option value={each}>
            {againstWords[each] ? t(againstWords[each]) : each}
          </option>
        {/each}
      </select>
    </div>
    <div>
      <label for="game-seed">{t('playtest.gameSeed')}</label>
      <input
        id="game-seed"
        type="number"
        min="0"
        max={seedLimit - 1}
        bind:value={seed}
      />
    </div>
    <div>
      <label for="game-turns">{t('playtest.gameTurns')}</label>
      <input
        id="game-turns"
        type="number"
        min="1"
        max="100"
        bind:value={turns}
      />
    </div>
    <div class="whole">
      <button
        disabled={!playable || !ready || busy}
        aria-describedby={ready && !playable ? 'start-reason' : undefined}
      >
        {t('playtest.start')}
      </button>
      {#if ready && !playable}
        <p id="start-reason" class="small">{t('playtest.needsPlayable')}</p>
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

  <p class="visually-hidden" aria-live="polite">{standing}</p>
  {#if refused}
    <Refusal problem={refused} />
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
  .replay {
    margin-block-start: var(--space-3);
  }
</style>
