<script lang="ts">
  import {when} from '../lib/format.ts';
  import type {Rank, View} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const held = $derived(view.collection);
  const of = (have: number, all: number) => t('collection.of', {have, all});
  const reading = (rank: Rank) =>
    t('ranks.reading', {
      class: rank.class ?? '',
      level: rank.level ?? 0,
      step: rank.step ?? 0,
    });
</script>

<section id="collection" aria-labelledby="collection-heading">
  <h2 id="collection-heading">{t('collection.heading')}</h2>
  {#if held}
    <p>
      {t('collection.held', {
        cards: held.cards,
        copies: held.copies,
        when: when(held.seen_at),
      })}
    </p>
    {#if held.catalog_cards === null}
      <p class="explain">{t('collection.no_catalog')}</p>
    {:else}
      <Wide caption={t('collection.caption')}>
        <thead>
          <tr>
            <th scope="col">{t('collection.set')}</th>
            <th scope="col">{t('collection.cards')}</th>
            <th scope="col">{t('collection.copies')}</th>
          </tr>
        </thead>
        <tbody>
          {#each held.sets as set (set.set)}
            <tr>
              <th scope="row">{set.set}</th>
              <td>{of(set.owned, set.cards)}</td>
              <td>{of(set.copies_owned, set.copies)}</td>
            </tr>
          {/each}
        </tbody>
      </Wide>
      <p class="explain">
        {t('collection.catalog', {cards: held.catalog_cards})}
      </p>
    {/if}
  {:else}
    <p>{t('collection.none')}</p>
  {/if}

  {#if view.counters}
    <Wide
      caption={t('collection.counters', {when: when(view.counters.seen_at)})}
    >
      <thead>
        <tr>
          <th scope="col">{t('collection.counter')}</th>
          <th scope="col">{t('collection.value')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.counters.counters as counter (counter.counter)}
          <tr>
            <th scope="row">{counter.counter}</th>
            <td>{counter.value}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
  {/if}

  <h3>{t('ranks.heading')}</h3>
  {#if view.ranks.length === 0}
    <p>{t('ranks.none')}</p>
  {:else}
    <Wide caption={t('ranks.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('ranks.when')}</th>
          <th scope="col">{t('ranks.ladder')}</th>
          <th scope="col">{t('ranks.rank')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.ranks as rank, index (index)}
          <tr>
            <td>{when(rank.seen_at)}</td>
            <td>{rank.ladder}</td>
            <td>{reading(rank)}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
  {/if}
</section>
