<!-- How many of an import's rows have each status, in the order a summary says them, leaving out a status no row has. -->
<script lang="ts" module>
  /** The tone each status of an import's row is shown in. */
  export const statusTones = {
    matched: 'good',
    ambiguous: 'warning',
    unmatched: 'bad',
    unreadable: 'bad',
    other_game: 'neutral',
  } as const;
</script>

<script lang="ts">
  import {rowStatuses, type ImportRowRecord} from '#lib/collection.ts';
  import {t} from '#lib/words.ts';
  import Status from '../play/Status.svelte';

  interface Props {
    counts: Record<ImportRowRecord['status'], number>;
  }

  const {counts}: Props = $props();
</script>

<ul class="counts">
  {#each rowStatuses as status (status)}
    {#if counts[status]}
      <li>
        <Status tone={statusTones[status]}>
          {t('collection.imports.count', {status, count: counts[status]})}
        </Status>
      </li>
    {/if}
  {/each}
</ul>

<style>
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
