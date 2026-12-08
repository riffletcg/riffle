<script lang="ts">
  import {cardName} from '../lib/format.ts';
  import type {Rarity, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const folder = $derived(
    view.paths.find(opened => opened.what === 'wanted')?.path ?? '',
  );
  const rarity = (rarity: Rarity | null) =>
    rarity ? t(`rarity.${rarity}` as MessageKey) : t('crafting.unpriced');
  /** Counts by rarity in words, such as "4 rare, 2 mythic". */
  const counts = (by: Partial<Record<Rarity, number>>) =>
    Object.entries(by)
      .map(([kind, count]) =>
        t('rarity.count', {count, rarity: rarity(kind as Rarity)}),
      )
      .join(', ') || t('crafting.nothing');
</script>

<section id="crafting" aria-labelledby="crafting-heading">
  <h2 id="crafting-heading">{t('crafting.heading')}</h2>
  {#each view.crafting as plan (plan.client)}
    <p>
      {plan.held
        ? t('crafting.held', {held: counts(plan.held)})
        : t('crafting.held.none')}
    </p>
    {#if plan.lists.length === 0}
      <p>{t('crafting.none', {folder})}</p>
    {:else}
      <Wide caption={t('crafting.lists')}>
        <thead>
          <tr>
            <th scope="col">{t('crafting.list')}</th>
            <th scope="col">{t('crafting.copies')}</th>
            <th scope="col">{t('crafting.needs')}</th>
            <th scope="col">{t('crafting.finish')}</th>
          </tr>
        </thead>
        <tbody>
          {#each plan.lists as list (list.list)}
            <tr>
              <th scope="row">
                {list.list}
                {#if list.unknown.length}
                  <br /><span class="hint">
                    {t('crafting.unknown', {names: list.unknown.join(', ')})}
                  </span>
                {/if}
              </th>
              <td>{list.copies}</td>
              <td>{counts(list.needs)}</td>
              <td>{list.can_finish ? t('crafting.yes') : t('crafting.no')}</td>
            </tr>
          {/each}
        </tbody>
      </Wide>
      {#if plan.next.length}
        <Wide caption={t('crafting.next')}>
          <thead>
            <tr>
              <th scope="col">{t('cards.card')}</th>
              <th scope="col">{t('crafting.rarity')}</th>
              <th scope="col">{t('crafting.in_lists')}</th>
              <th scope="col">{t('crafting.short')}</th>
            </tr>
          </thead>
          <tbody>
            {#each plan.next as card (card.card)}
              <tr>
                <th scope="row">
                  {cardName(card.card, {[card.card]: card.name})}
                </th>
                <td>{rarity(card.rarity)}</td>
                <td>{card.lists}</td>
                <td>{card.copies}</td>
              </tr>
            {/each}
          </tbody>
        </Wide>
      {/if}
      <p class="explain">{t('crafting.explain')}</p>
    {/if}
  {:else}
    <p>{t('crafting.no_catalog')}</p>
  {/each}
</section>
