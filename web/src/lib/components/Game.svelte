<!-- A game in progress as the person's seat sees it: where it stands, every place's cards, the decision put to them, and their choices so far. -->
<script lang="ts" module>
  import type {MessageKey} from '#lib/i18n.ts';
  import {engine, type Observation} from '#lib/playtest/types.ts';
  import {t} from '#lib/words.ts';

  // Each game's steps, by the name the engine gives them.
  const stepsOf: Record<string, Record<string, MessageKey>> = {
    mtg: {
      untap: 'playtest.step.untap',
      upkeep: 'playtest.step.upkeep',
      draw: 'playtest.step.draw',
      precombat_main: 'playtest.step.precombat_main',
      beginning_of_combat: 'playtest.step.beginning_of_combat',
      declare_attackers: 'playtest.step.declare_attackers',
      declare_blockers: 'playtest.step.declare_blockers',
      combat_damage: 'playtest.step.combat_damage',
      end_of_combat: 'playtest.step.end_of_combat',
      postcombat_main: 'playtest.step.postcombat_main',
      end: 'playtest.step.end',
      cleanup: 'playtest.step.cleanup',
    },
    fab: {
      start: 'playtest.step.fab.start',
      action: 'playtest.step.fab.action',
      end: 'playtest.step.fab.end',
      layer: 'playtest.step.fab.layer',
      attack: 'playtest.step.fab.attack',
      defend: 'playtest.step.fab.defend',
      reaction: 'playtest.step.fab.reaction',
      damage: 'playtest.step.fab.damage',
      resolution: 'playtest.step.fab.resolution',
      close: 'playtest.step.fab.close',
    },
  };

  /** Names a step of a game. */
  export function stepWords(game: string, step: string): string {
    const key = stepsOf[game]?.[step];
    return key ? t(key) : t('playtest.step.other', {step});
  }

  /** Says where a game stands; before the first turn, the players are choosing their opening hands. */
  export function whereWords({view, state}: Observation): string {
    return view.step
      ? t('playtest.where', {
          turn: view.turn,
          active: view.active === view.seat ? 'you' : 'other',
          step: stepWords(state.game, view.step),
        })
      : t('playtest.beforeGame');
  }

  /** Says how a game ended. */
  export function overWords({winner, view}: Observation): string {
    return t('playtest.over', {
      winner:
        winner === null ? 'none' : winner === view.seat ? 'you' : 'opponent',
    });
  }
</script>

<script lang="ts">
  import {tick} from 'svelte';
  import {
    kindOf,
    type Decided,
    type Named,
    type Offered,
    type Seen,
    type SeenPlayer,
    type SeenZone,
    zoneOf,
  } from '#lib/playtest/types.ts';
  import Scrolling from './Scrolling.svelte';

  interface Props {
    observed: Observation;
    /** The person's choices so far, oldest first. */
    decided: Decided[];
    /** Whether the engine is still working out the last choice. */
    busy: boolean;
    /** Gives the engine the person's choice, and settles once it has answered. */
    onchoose: (place: number) => Promise<void>;
  }

  const {observed, decided, busy, onchoose}: Props = $props();

  // The decisions whose words name no object.
  const questions: Record<string, MessageKey> = {
    priority: 'playtest.asked.priority',
    replacement: 'playtest.asked.replacement',
    copy: 'playtest.asked.copy',
    sacrifice: 'playtest.asked.sacrifice',
    give: 'playtest.asked.give',
    x: 'playtest.asked.x',
    way: 'playtest.asked.way',
    mode: 'playtest.asked.mode',
    order: 'playtest.asked.order',
    spend: 'playtest.asked.spend',
    may: 'playtest.asked.may',
    scry: 'playtest.asked.scry',
    surveil: 'playtest.asked.surveil',
    search: 'playtest.asked.search',
    choose: 'playtest.asked.choose',
    mana: 'playtest.asked.mana',
    colour: 'playtest.asked.colour',
    mulligan: 'playtest.asked.mulligan',
    bottom: 'playtest.asked.bottom',
    discard: 'playtest.asked.discard',
    pitch: 'playtest.asked.pitch',
    arsenal: 'playtest.asked.arsenal',
  };
  // The options whose words name the object they are about, or nothing.
  const named: Record<string, MessageKey> = {
    play_land: 'playtest.choice.play_land',
    cast: 'playtest.choice.cast',
    activate: 'playtest.choice.activate',
    object: 'playtest.choice.object',
  };
  const plain: Record<string, MessageKey> = {
    pass: 'playtest.choice.pass',
    yes: 'playtest.choice.yes',
    no: 'playtest.choice.no',
    pay_automatically: 'playtest.choice.pay_automatically',
    keep: 'playtest.choice.keep',
    mulligan: 'playtest.choice.mulligan',
  };

  const view = $derived(observed.view);
  // A game that pitches cards for resources, as Flesh and Blood does, also
  // counts action points; the engine leaves them out of the view while a
  // player has none.
  const actions = $derived(
    'pitch' in (engine.played[observed.state.game]?.zones ?? {}),
  );
  // Every player has the zones the game declares, in the same order.
  const columns = $derived(view.players[0]?.zones ?? []);
  /** A zone's name in the game being played. */
  const zoneName = (zone: SeenZone) => t('playtest.zone', {zone: zone.called});
  // Every object this seat can see, by its number, so a decision can name it.
  const seen = $derived(
    new Map(
      [
        ...[
          ...view.zones,
          ...view.players.flatMap(player => player.zones),
        ].flatMap(zone => zone.cards ?? []),
        ...view.players.flatMap(player => player.revealed ?? []),
      ].map(object => [object.id, object.name]),
    ),
  );
  const battlefield = $derived(zoneOf(view.zones, 'battlefield'));
  const mine = $derived(
    (battlefield?.cards ?? []).filter(
      object => object.controller === view.seat,
    ),
  );
  const theirs = $derived(
    (battlefield?.cards ?? []).filter(
      object => object.controller !== view.seat,
    ),
  );
  /**
   * The zones of a player's that the seat can see into and that hold cards,
   * and the person's own hand however few it holds. A seat that controls
   * another player's turn sees that player's hand too.
   */
  const shownZones = (player: SeenPlayer, seat: number) =>
    player.zones.filter(
      zone =>
        zone.cards &&
        (zone.cards.length > 0 || (seat === view.seat && zone.zone === 'hand')),
    );

  const who = (seat: number) => (seat === view.seat ? 'you' : 'other');
  // A face-down card the seat may not look at has no name.
  const nameOf = (id: unknown) => seen.get(Number(id)) || t('playtest.aCard');

  /** The decision put to the person, in words. */
  function question(asked: Named): string {
    const kind = kindOf(asked);
    const value = typeof asked === 'string' ? undefined : asked[kind];
    switch (kind) {
      case 'target': {
        const of = seen.get((value as {of: number}).of);
        return of
          ? t('playtest.asked.targetFor', {name: of})
          : t('playtest.asked.target');
      }
      case 'cost':
        return t('playtest.asked.cost', {cost: String(value)});
      case 'attack':
        return t('playtest.asked.attack', {name: nameOf(value)});
      case 'block':
        return t('playtest.asked.block', {name: nameOf(value)});
      case 'defend':
        return t('playtest.asked.defend', {name: nameOf(value)});
      case 'assign':
        return t('playtest.asked.assign', {
          name: nameOf((value as {from: number}).from),
        });
      default:
        return t(questions[kind] ?? 'playtest.asked.other');
    }
  }

  /** An option, in words. */
  function option({choice, name}: Offered, place: number): string {
    const kind = kindOf(choice);
    const value = typeof choice === 'string' ? undefined : choice[kind];
    const object = name ?? t('playtest.aCard');
    if (named[kind]) {
      return t(named[kind], {name: object});
    }
    if (plain[kind]) {
      return t(plain[kind]);
    }
    switch (kind) {
      case 'target': {
        const target = value as {player?: number};
        return target.player === undefined
          ? t('playtest.choice.object', {name: object})
          : t('playtest.choice.player', {who: who(target.player)});
      }
      case 'mana':
        return t('playtest.choice.mana', {kind: Number(value) + 1});
      case 'number':
        return t('playtest.choice.number', {number: Number(value)});
      default:
        return t('playtest.choice.other', {place: place + 1});
    }
  }

  /**
   * The words of each option on offer. Options that read alike, such as one
   * land among several of the same name, are told apart by their place.
   */
  const options = $derived.by(() => {
    const words = (observed.asking?.options ?? []).map(option);
    return words.map((word, place) => {
      const alike = words.filter(other => other === word).length;
      const nth = words
        .slice(0, place + 1)
        .filter(other => other === word).length;
      return alike > 1
        ? t('playtest.choice.nth', {choice: word, nth, alike})
        : word;
    });
  });

  const objectWords = (object: Seen) =>
    t('playtest.object', {
      name: object.name || t('playtest.faceDown'),
      tapped: object.tapped ? 'yes' : 'no',
      strength: object.power === null ? 'no' : 'yes',
      power: object.power ?? 0,
      toughness: object.toughness ?? 0,
    });

  const where = $derived(whereWords(observed));
  const over = $derived(overWords(observed));

  let heading = $state<HTMLElement>();

  // Once the engine has answered, the keyboard and a screen reader go on from
  // the new decision, since the button that was pressed is gone.
  async function choose(place: number) {
    await onchoose(place);
    await tick();
    heading?.focus();
  }
</script>

{#snippet objects(list: Seen[], labelledby: string)}
  {#if list.length}
    <ul aria-labelledby={labelledby}>
      {#each list as object (object.id)}
        <li><bdi>{objectWords(object)}</bdi></li>
      {/each}
    </ul>
  {:else}
    <p>{t('playtest.nothing')}</p>
  {/if}
{/snippet}

<p class="where">{where}</p>

<h3 id="players">{t('playtest.players')}</h3>
<Scrolling labelledby="players">
  <table aria-labelledby="players">
    <thead>
      <tr>
        <th scope="col">{t('playtest.player')}</th>
        <th scope="col" class="number">{t('playtest.life')}</th>
        {#each columns as zone (zone.zone)}
          <th scope="col" class="number">{zoneName(zone)}</th>
        {/each}
        {#if actions}
          <th scope="col" class="number">{t('playtest.actions')}</th>
        {/if}
      </tr>
    </thead>
    <tbody>
      {#each view.players as player, seat (seat)}
        <tr>
          <th scope="row">{t('playtest.who', {who: who(seat)})}</th>
          <td class="number">{player.life}</td>
          {#each player.zones as zone (zone.zone)}
            <td class="number">{zone.count}</td>
          {/each}
          {#if actions}
            <td class="number">{player.actions ?? 0}</td>
          {/if}
        </tr>
      {/each}
    </tbody>
  </table>
</Scrolling>

{#each view.players as player, seat (seat)}
  {#each shownZones(player, seat) as zone (zone.zone)}
    <h3 id="zone-{seat}-{zone.zone}">
      {t('playtest.zoneOf', {who: who(seat), zone: zone.called})}
    </h3>
    {@render objects(zone.cards ?? [], `zone-${seat}-${zone.zone}`)}
  {/each}
  {#if player.revealed?.length}
    <h3 id="revealed-{seat}">{t('playtest.revealed', {who: who(seat)})}</h3>
    {@render objects(player.revealed, `revealed-${seat}`)}
  {/if}
{/each}

{#each view.zones as zone (zone.zone)}
  {#if zone.zone === 'battlefield'}
    <h3>{zoneName(zone)}</h3>
    <h4 id="mine">{t('playtest.yours')}</h4>
    {@render objects(mine, 'mine')}
    <h4 id="theirs">{t('playtest.theirs')}</h4>
    {@render objects(theirs, 'theirs')}
  {:else if zone.cards?.length}
    <h3 id="zone-{zone.zone}">{zoneName(zone)}</h3>
    {@render objects(zone.cards, `zone-${zone.zone}`)}
  {/if}
{/each}

<section class="decision" aria-labelledby="decision">
  {#if observed.over}
    <h3 id="decision" tabindex="-1" bind:this={heading}>{over}</h3>
  {:else if observed.asking}
    <p class="small">{t('playtest.decision')}</p>
    <h3 id="decision" tabindex="-1" bind:this={heading}>
      {question(observed.asking.asked)}
    </h3>
    <ul class="options">
      {#each options as words, place (place)}
        <li>
          <button type="button" disabled={busy} onclick={() => choose(place)}>
            {words}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<h3 id="log">{t('playtest.log')}</h3>
{#if decided.length}
  <ol aria-labelledby="log">
    {#each decided as each, at (at)}
      <li>
        {t('playtest.logEntry', {
          when: each.step
            ? t('playtest.turnStep', {
                turn: each.turn,
                step: stepWords(observed.state.game, each.step),
              })
            : t('playtest.beforeGame'),
          asked: question(each.asked),
          chosen: option(each.chosen, each.place),
        })}
      </li>
    {/each}
  </ol>
{:else}
  <p>{t('playtest.noChoices')}</p>
{/if}

<style>
  .where {
    font-weight: bold;
  }

  .decision {
    margin-block: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 0.0625rem solid var(--color-tint-strong);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  .options {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    padding: 0;
    list-style: none;
  }

  h4 {
    margin-block: var(--space-2) var(--space-1);
    font-size: var(--size-text);
    font-weight: normal;
    font-style: italic;
  }
</style>
