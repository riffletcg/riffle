<!-- What the rules engine can play of one list: a verdict, and each card with how far its behaviour is trusted. -->
<script lang="ts">
  import type {MessageKey} from '#lib/i18n.ts';
  import type {CoveredCard, Coverage, Status} from '#lib/playtest/types.ts';
  import {t} from '#lib/words.ts';
  import Badge, {type Tone} from './Badge.svelte';
  import Icon from './Icon.svelte';
  import Refusal from './Refusal.svelte';
  import Scrolling from './Scrolling.svelte';

  interface Props {
    /** The id the table is named from. */
    id: string;
    /** Which list this is. */
    list: string;
    coverage: Coverage;
  }

  const {id, list, coverage}: Props = $props();

  // How far the engine is trusted with a card, in words and in a badge's tone.
  const statuses: Record<Status, {words: MessageKey; tone: Tone}> = {
    tested: {words: 'playtest.status.tested', tone: 'good'},
    executes: {words: 'playtest.status.executes', tone: 'info'},
    written: {words: 'playtest.status.written', tone: 'warning'},
  };

  /** What the engine can do with a card, and why it cannot play one. */
  function can(card: CoveredCard): {words: MessageKey; tone: Tone} {
    if (card.status) {
      return statuses[card.status];
    }
    return {
      words: card.item_id
        ? 'playtest.status.none'
        : 'playtest.status.unmatched',
      tone: 'bad',
    };
  }

  // The core's findings that a row of the table already says.
  const saidByRow = new Set(['list.name_unknown']);

  const unplayable = $derived(
    coverage.cards.filter(card => !card.status).length,
  );
  // Why a run would refuse the list, whatever its cards, and what the core
  // found wrong with its lines.
  const reasons = $derived([
    ...coverage.refusals,
    ...coverage.list_problems.filter(found => !saidByRow.has(found.code)),
  ]);
</script>

<h3 {id}>{t('playtest.coverageOf', {list})}</h3>
{#if !coverage.cards.length}
  <p class="small">{t('playtest.empty')}</p>
{:else}
  <p class="verdict" class:playable={coverage.playable}>
    <Icon name={coverage.playable ? 'check' : 'alert'} size={18} />
    <span>
      {#if coverage.playable}
        {t('playtest.playable', {lowest: coverage.lowest ?? ''})}
      {:else if unplayable}
        {t('playtest.unplayable', {count: unplayable})}
      {:else}
        {t('playtest.refused')}
      {/if}
    </span>
  </p>
  {#if reasons.length}
    <Refusal problem={reasons} alert={false} />
  {/if}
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
          {@const {words, tone} = can(card)}
          <tr>
            <td class="number">{card.count}</td>
            <th scope="row"><bdi>{card.name}</bdi></th>
            <td>{card.section}</td>
            <td class="status"><Badge {tone}>{t(words)}</Badge></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{/if}

<style>
  h3 {
    margin-block-start: 0;
  }

  .verdict {
    display: flex;
    align-items: start;
    gap: var(--space-1);
    max-inline-size: none;
    padding: var(--space-1-5) var(--space-2);
    border-radius: var(--radius-small);
    background: var(--tone-bad-bg);
    color: var(--tone-bad);
    font-size: var(--size-small);
    font-weight: 600;
  }

  .verdict.playable {
    background: var(--tone-good-bg);
    color: var(--tone-good);
  }

  /* A status is a few words, which wrap rather than push the table wider than a phone. */
  .status {
    min-inline-size: 9rem;
  }

  .status :global(.badge) {
    white-space: normal;
  }

  .verdict :global(.icon) {
    flex: none;
    margin-block-start: 0.0625rem;
  }
</style>
