<script lang="ts">
  import {cardName} from '../lib/format.ts';
  import type {View} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import RateCells from './RateCells.svelte';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();
</script>

<section id="cards" aria-labelledby="cards-heading">
  <h2 id="cards-heading">{t('cards.heading')}</h2>
  {#if view.cards.length === 0}
    <p>{t('cards.none')}</p>
  {:else}
    <Wide caption={t('cards.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('cards.card')}</th>
          <th scope="col">{t('record.won')}</th>
          <th scope="col">{t('record.counted')}</th>
          <th scope="col">{t('record.share')}</th>
          <th scope="col">{t('record.interval')}</th>
          <th scope="col">{t('record.picture')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.cards as card (card.card)}
          <tr>
            <th scope="row">{cardName(card.card, view.names)}</th>
            <RateCells rate={card.games} />
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('cards.explain')}</p>
  {/if}
</section>
