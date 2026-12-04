<script lang="ts">
  import type {MessageKey} from '#lib/i18n.ts';
  import type {CoveredCard, Coverage, Status} from '#lib/playtest.ts';
  import {t} from '#lib/words.ts';
  import Scrolling from './Scrolling.svelte';

  interface Props {
    /** The id the table is named from. */
    id: string;
    /** Which list this is. */
    list: string;
    coverage: Coverage;
  }

  const {id, list, coverage}: Props = $props();

  const statusWords: Record<Status, MessageKey> = {
    tested: 'playtest.status.tested',
    executes: 'playtest.status.executes',
    written: 'playtest.status.written',
  };

  /** What the engine can do with a card, and why it cannot play one. */
  function can(card: CoveredCard): string {
    if (card.status) {
      return t(statusWords[card.status]);
    }
    return t(
      card.item_id ? 'playtest.status.none' : 'playtest.status.unmatched',
    );
  }

  const unplayable = $derived(
    coverage.cards.filter(card => !card.status).length,
  );
</script>

<h3 {id}>{t('playtest.coverageOf', {list})}</h3>
{#if !coverage.cards.length}
  <p>{t('playtest.empty')}</p>
{:else}
  <p class="verdict">
    {coverage.playable
      ? t('playtest.playable', {lowest: coverage.lowest ?? ''})
      : t('playtest.unplayable', {count: unplayable})}
  </p>
  <Scrolling labelledby={id}>
    <table aria-labelledby={id}>
      <thead>
        <tr>
          <th scope="col" class="number">{t('lists.count')}</th>
          <th scope="col">{t('set.card')}</th>
          <th scope="col">{t('lists.section')}</th>
          <th scope="col">{t('playtest.status')}</th>
        </tr>
      </thead>
      <tbody>
        {#each coverage.cards as card (card.line)}
          <tr class:missing={!card.status}>
            <td class="number">{card.count}</td>
            <th scope="row"><bdi>{card.name}</bdi></th>
            <td>{card.section}</td>
            <td>{can(card)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{/if}

<style>
  .verdict {
    font-weight: bold;
  }

  .missing td:last-child {
    font-weight: bold;
  }
</style>
