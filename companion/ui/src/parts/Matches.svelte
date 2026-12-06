<script lang="ts">
  import {when} from '../lib/format.ts';
  import type {Game, View} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  /** A result in words, so that it never rests on a colour or a mark. */
  function result(won: boolean | undefined): string {
    if (won === undefined) {
      return t('matches.open');
    }
    return won ? t('matches.won') : t('matches.lost');
  }

  function seat(game: Game): string {
    if (game.on_the_play === undefined) {
      return t('matches.seat_unknown');
    }
    return game.on_the_play ? t('matches.first') : t('matches.second');
  }
</script>

<section id="matches" aria-labelledby="matches-heading">
  <h2 id="matches-heading">{t('matches.heading')}</h2>
  {#if view.matches.length === 0}
    <p>{t('matches.none')}</p>
  {:else}
    <Wide caption={t('matches.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('matches.when')}</th>
          <th scope="col">{t('matches.event')}</th>
          <th scope="col">{t('matches.result')}</th>
          <th scope="col">{t('matches.games')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.matches as played (played.match_id)}
          <tr>
            <td>{when(played.started_at)}</td>
            <td>{played.event ?? t('matches.time_unknown')}</td>
            <td>{result(played.won)}</td>
            <td>
              {#each played.games as game (game.number)}
                {t('matches.game', {
                  number: game.number,
                  result: result(game.won).toLowerCase(),
                  seat: seat(game),
                  turns: game.turns ?? 0,
                })}<br />
              {/each}
            </td>
          </tr>
        {/each}
      </tbody>
    </Wide>
  {/if}
</section>
