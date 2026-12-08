<!-- Each player's chance of making an event's top cut, worked out by the core in the page's worker, with what it assumes; and the reader's chance after each result of this round. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {askCore} from '#lib/core.ts';
  import {evenRates, type CutQuestion, type Who} from '#lib/events.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {latest} from '#lib/worker.ts';
  import {coreText, number, percent, t} from '#lib/words.ts';
  import type {CutChance, CutOdds, Tiebreaker} from 'riffle-core';

  interface Props {
    question: CutQuestion;
    me: string;
    who: Who;
  }

  const {question, me, who}: Props = $props();

  // The share of matches drawn starts as the game's results show it, in
  // percent, and the reader may change it.
  // svelte-ignore state_referenced_locally
  const learned = question.projection.rates?.draw ?? 0;
  let drawn = $state(Math.round(learned * 1000) / 10);

  let odds = $state<CutOdds>();
  const asking = latest((asked: CutQuestion) =>
    askCore('cut_odds', asked.players, asked.tables, asked.projection),
  );

  $effect(() => {
    const share = Number.isFinite(drawn)
      ? Math.min(100, Math.max(0, drawn)) / 100
      : 0;
    const asked = $state.snapshot(question);
    asked.projection.rates = evenRates(share);
    void asking(asked).then(answer => {
      odds = answer ?? odds;
    });
  });

  const {scoring, rounds, cut, runs} = $derived(question.projection);
  const chance = ({chance, error}: CutChance) =>
    error === undefined
      ? percent(chance)
      : t('events.cut.estimate', {
          chance: percent(chance),
          error: percent(error),
        });
  const results = ['win', 'draw', 'loss'] as const;
  const tiebreakers: Record<Tiebreaker, MessageKey> = {
    opponents_match_win: 'events.tiebreaker.opponentsMatchWin',
    game_win: 'events.tiebreaker.gameWin',
    opponents_game_win: 'events.tiebreaker.opponentsGameWin',
    opponents_opponents_match_win:
      'events.tiebreaker.opponentsOpponentsMatchWin',
    cumulative_match_points: 'events.tiebreaker.cumulativeMatchPoints',
    match_loss: 'events.tiebreaker.matchLoss',
    opponents_match_loss: 'events.tiebreaker.opponentsMatchLoss',
    opponents_cumulative_match_points:
      'events.tiebreaker.opponentsCumulativeMatchPoints',
    random: 'events.tiebreaker.random',
  };
</script>

<Panel title={t('events.cut.title', {cut})} id="cut-odds">
  <p>{t('events.cut.explain', {cut, rounds})}</p>
  <div class="drawn">
    <label for="cut-drawn">{t('events.cut.drawn')}</label>
    <input
      id="cut-drawn"
      type="number"
      inputmode="decimal"
      min="0"
      max="100"
      step="0.1"
      aria-describedby="cut-drawn-from"
      bind:value={drawn}
    />
    <p id="cut-drawn-from" class="small">
      {t('events.cut.drawnFrom', {
        learned: learned > 0 ? 'yes' : 'no',
        share: percent(learned),
      })}
    </p>
  </div>
  <p class="small">
    {t('events.cut.scoring', {
      win: scoring.win,
      draw: scoring.draw,
      bye: scoring.bye,
      played: String(scoring.bye_is_played),
    })}
  </p>
  <ol class="small">
    {#each scoring.tiebreakers as rule (rule.tiebreaker)}
      <li>
        {t(tiebreakers[rule.tiebreaker], {
          floor: percent(rule.floor),
        })}
      </li>
    {/each}
  </ol>
  <noscript><p class="small">{t('events.cut.needsScripts')}</p></noscript>
  <div role="status">
    {#if odds?.problems?.length}
      {#each odds.problems as problem, at (at)}
        <p>{coreText(problem.code, problem.params)}</p>
      {/each}
    {:else if odds}
      <p class="small">
        {odds.method === 'exact'
          ? t('events.cut.exact')
          : t('events.cut.estimated', {runs: number(runs)})}
      </p>
      {#if odds.this_round}
        {@const round = odds.this_round}
        <ul class="round">
          {#each results as result (result)}
            <li>
              {t('events.cut.ifResult', {
                result,
                opponent: who(round.opponent, 'inside'),
                chance: chance(round[result]),
              })}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</Panel>

{#if odds?.players.length}
  <Panel title={t('events.cut.chances')} id="cut-chances" flush>
    <Scrolling labelledby="cut-chances">
      <table aria-labelledby="cut-chances">
        <thead>
          <tr>
            <th scope="col" class="number">{t('events.place')}</th>
            <th scope="col">{t('events.player')}</th>
            <th scope="col" class="number">{t('events.cut.chance')}</th>
          </tr>
        </thead>
        <tbody>
          {#each odds.players as row, place (row.player)}
            <tr class:you={row.player === me}>
              <td class="number">{number(place + 1)}</td>
              <th scope="row">{who(row.player)}</th>
              <td class="number strong">{chance(row.cut)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>
{/if}

<style>
  .drawn {
    max-inline-size: 20rem;
    margin-block-end: var(--space-2);
  }

  ol,
  .round {
    margin-block: 0 var(--space-2);
  }

  .strong {
    font-weight: 650;
  }

  .you > * {
    background: var(--color-tint);
  }
</style>
