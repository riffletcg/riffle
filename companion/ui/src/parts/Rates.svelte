<script lang="ts">
  import {mostCards, rateCell, when} from '../lib/format.ts';
  import type {MulliganRecord, Rate, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';
  import RateCells from './RateCells.svelte';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const all = $derived(view.records.all);
  const rows = $derived<[MessageKey, Rate][]>([
    ['record.matches', all.matches],
    ['record.on_the_play', all.on_the_play],
    ['record.on_the_draw', all.on_the_draw],
  ]);

  const taken = (row: MulliganRecord) =>
    row.or_more
      ? t('mulligans.or_more', {mulligans: row.mulligans})
      : t('mulligans.count', {mulligans: row.mulligans});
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
          <tr>
            <th scope="row">{t(label)}</th>
            <RateCells {rate} />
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
            <td>{rateCell(deck.matches)}</td>
            <td>{rateCell(deck.on_the_play)}</td>
            <td>{rateCell(deck.on_the_draw)}</td>
            <td>{when(deck.last_played)}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('decks.explain')}</p>
  {/if}

  <h3>{t('mulligans.heading')}</h3>
  {#if view.mulligans.every(row => row.games.n === 0)}
    <p>{t('record.none')}</p>
  {:else}
    <Wide caption={t('mulligans.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('mulligans.taken')}</th>
          <th scope="col">{t('mulligans.games')}</th>
          <th scope="col">{t('record.on_the_play')}</th>
          <th scope="col">{t('record.on_the_draw')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.mulligans as row (row.mulligans)}
          <tr>
            <th scope="row">{taken(row)}</th>
            <td>{rateCell(row.games)}</td>
            <td>{rateCell(row.on_the_play)}</td>
            <td>{rateCell(row.on_the_draw)}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('mulligans.explain')}</p>
  {/if}
</section>
