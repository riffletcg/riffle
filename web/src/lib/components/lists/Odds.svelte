<!-- The odds of drawing at least so many cards of a group by a turn, worked exactly by the core in its worker. -->
<script lang="ts">
  import {askCore} from '#lib/core.ts';
  import type {Game} from '#lib/games.ts';
  import {latest} from '#lib/worker.ts';
  import {t} from '#lib/words.ts';
  import type {Exact, ResolvedEntry, Row} from 'riffle-core';
  import Panel from '../Panel.svelte';

  interface Props {
    game: Game;
    entries: ResolvedEntry[];
    /** One row for each item, as the core's search reads it. */
    items: Map<string, Row>;
  }

  const {game, entries, items}: Props = $props();

  // A group of cards whose odds are asked for, by default, in each game.
  const groups: Record<Game, string> = {mtg: 't:land', fab: 'pitch=3'};
  // How many cards a game's opening hand holds.
  const hands: Record<Game, number> = {mtg: 7, fab: 4};

  // The page draws this anew for each game, so the group starts as the game's own.
  // svelte-ignore state_referenced_locally
  let group = $state(groups[game]);
  let turn = $state(1);
  let atLeast = $state(1);
  let onThePlay = $state(true);

  const total = $derived(entries.reduce((sum, e) => sum + e.entry.count, 0));
  // The chance last worked out, with what it was worked out for.
  let odds = $state<{
    chance?: Exact;
    group: number;
    total: number;
    atLeast: number;
    turn: number;
  }>();

  /** Works out the odds in the core's worker: the cards of the group, then the chance. */
  async function work(
    asked: string,
    cards: number,
    by: number,
    play: boolean,
    least: number,
  ) {
    const listed = [...new Set(entries.flatMap(e => e.item_id ?? []))];
    const [found, seen] = await Promise.all([
      askCore(
        'search',
        game,
        asked,
        listed.flatMap(id => (items.has(id) ? [items.get(id)!] : [])),
      ),
      askCore('cards_seen', hands[game], by, play),
    ]);
    const ids = new Set(found.ids);
    const grouped = entries.reduce(
      (sum, e) => sum + (e.item_id && ids.has(e.item_id) ? e.entry.count : 0),
      0,
    );
    const drawn = await askCore(
      'draw',
      cards,
      grouped,
      Math.min(seen.cards, cards),
      least,
    );
    return {
      chance: drawn.at_least,
      group: grouped,
      total: cards,
      atLeast: least,
      turn: by,
    };
  }
  const working = latest(work);

  $effect(() => {
    if (!total) {
      odds = undefined;
      return;
    }
    void working(group, total, turn, onThePlay, atLeast).then(answer => {
      odds = answer ?? odds;
    });
  });
</script>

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
    {#if odds?.chance}
      {t('lists.chance', {
        group: odds.group,
        total: odds.total,
        atLeast: odds.atLeast,
        turn: odds.turn,
        percent: odds.chance.value,
        numerator: odds.chance.numerator,
        denominator: odds.chance.denominator,
      })}
    {/if}
  </p>
</Panel>

<style>
  .odds {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 var(--space-2);
  }

  .odds .group {
    grid-column: 1 / -1;
  }

  .odds input {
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
</style>
