<script lang="ts">
  import {mostCards, rateWords, when} from '../lib/format.ts';
  import type {Rate, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';
  import Interval from './Interval.svelte';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const all = $derived(view.records.all);
  const rows = $derived<[MessageKey, Rate][]>([
    ['record.matches', all.matches],
    ['record.on_the_play', all.on_the_play],
    ['record.on_the_draw', all.on_the_draw],
  ]);

  function cell(rate: Rate): string {
    const words = rateWords(rate);
    return words.known
      ? t('decks.cell', {
          wins: rate.wins,
          n: rate.n,
          share: words.share,
          low: words.low,
          high: words.high,
        })
      : t('decks.cell.none');
  }
</script>

<section id="rates" aria-labelledby="rates-heading">
  <h2 id="rates-heading">{t('record.heading')}</h2>
  {#if all.matches.n + all.on_the_play.n + all.on_the_draw.n === 0}
    <p>{t('record.none')}</p>
  {:else}
    <Wide caption={t('record.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('record.what')}</th>
          <th scope="col">{t('record.won')}</th>
          <th scope="col">{t('record.counted')}</th>
          <th scope="col">{t('record.share')}</th>
          <th scope="col">{t('record.interval')}</th>
          <th scope="col">{t('record.picture')}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as [label, rate] (label)}
          {@const words = rateWords(rate)}
          <tr>
            <th scope="row">{t(label)}</th>
            <td>{rate.wins}</td>
            <td>{words.counted}</td>
            {#if words.known}
              <td>{words.share}</td>
              <td>{words.range}</td>
              <td><Interval {words} /></td>
            {:else}
              <td colspan="3">{t('record.unknown')}</td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('record.explain')}</p>
  {/if}

  <h3 id="decks-heading">{t('decks.heading')}</h3>
  {#if view.records.decks.length === 0}
    <p>{t('decks.none')}</p>
  {:else}
    <Wide caption={t('decks.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('decks.deck')}</th>
          <th scope="col">{t('record.matches')}</th>
          <th scope="col">{t('record.on_the_play')}</th>
          <th scope="col">{t('record.on_the_draw')}</th>
          <th scope="col">{t('decks.last')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.records.decks as deck (deck.deck)}
          <tr>
            <th scope="row">
              {t('decks.name', {deck: deck.deck.slice(0, 6)})}<br />
              <span class="hint">
                {t('decks.cards', {
                  cards: deck.main.reduce((sum, card) => sum + card.count, 0),
                  most: mostCards(deck.main, view.names),
                })}
              </span>
            </th>
            <td>{cell(deck.matches)}</td>
            <td>{cell(deck.on_the_play)}</td>
            <td>{cell(deck.on_the_draw)}</td>
            <td>{when(deck.last_played)}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('decks.explain')}</p>
  {/if}
</section>
