<!-- What sync left for the person to check: a field another device changed too, with a choice of whose value stands, and a change Riffle refused. -->
<script lang="ts">
  import {shown, t} from '#lib/words.ts';
  import type {Notice} from 'riffle-core';
  import Panel from '../Panel.svelte';
  import Refusal from '../Refusal.svelte';

  interface Props {
    notices: Notice[];
    /** Keeps the value the other device saved, which already stands, and forgets the notice. */
    onkeep: (notice: Notice) => void;
    /** Keeps this device's values where another device changed the same fields. */
    onkeepmine: (notice: Notice) => void;
  }

  const {notices, onkeep, onkeepmine}: Props = $props();
</script>

<Panel title={t('collection.notices')}>
  <ul class="notices">
    {#each notices as notice (notice.id)}
      <li>
        {#if notice.kind === 'field_conflict'}
          {@const fields = JSON.parse(notice.detail).fields as Record<
            string,
            {mine: unknown; theirs: unknown}
          >}
          {#each Object.entries(fields) as [name, values] (name)}
            <p>
              {t('collection.conflict', {
                field: name,
                mine: shown(values.mine),
                theirs: shown(values.theirs),
              })}
            </p>
          {/each}
          <div class="buttons">
            <button
              type="button"
              class="quiet"
              onclick={() => onkeepmine(notice)}
            >
              {t('collection.keepMine')}
            </button>
            <button type="button" class="quiet" onclick={() => onkeep(notice)}>
              {t('collection.keepTheirs')}
            </button>
          </div>
        {:else if notice.kind === 'refused'}
          <p>{t('collection.refusedChange')}</p>
          <Refusal
            problem={{code: JSON.parse(notice.detail).code, params: {}}}
          />
          <button type="button" class="quiet" onclick={() => onkeep(notice)}>
            {t('collection.dismiss')}
          </button>
        {:else}
          <p>{t('collection.notice', {kind: notice.kind})}</p>
          <button type="button" class="quiet" onclick={() => onkeep(notice)}>
            {t('collection.dismiss')}
          </button>
        {/if}
      </li>
    {/each}
  </ul>
</Panel>

<style>
  .notices {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notices > li + li {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .notices p {
    margin-block-end: var(--space-1);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
</style>
