<!-- A row of figures, each a tile with its label, its value, and an optional note, such as a deck's counts. -->
<script lang="ts" module>
  export interface Stat {
    label: string;
    /** A number is written in the reader's language; a string is shown as it is. */
    value: number | string;
    note?: string;
  }
</script>

<script lang="ts">
  import {page} from '$app/state';

  interface Props {
    stats: Stat[];
  }

  const {stats}: Props = $props();

  const written = (value: number | string) =>
    typeof value === 'number'
      ? new Intl.NumberFormat(page.data.messages.locale).format(value)
      : value;
</script>

<dl class="stats">
  {#each stats as stat (stat.label)}
    <div class="stat">
      <dt>{stat.label}</dt>
      <dd class="value">{written(stat.value)}</dd>
      {#if stat.note}
        <dd class="note">{stat.note}</dd>
      {/if}
    </div>
  {/each}
</dl>

<style>
  /* The tiles of a row that is not full grow to fill it, so no empty cell shows the lines behind. */
  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 0.0625rem;
    max-inline-size: none;
    padding: 0;
    overflow: hidden;
    background: var(--color-line);
  }

  .stat {
    display: flex;
    flex: 1 1 10rem;
    flex-direction: column;
    gap: var(--space-0-5);
    padding: var(--space-1-5) var(--space-2);
    background: var(--color-surface);
  }

  dt {
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-caps);
    line-height: var(--leading-dense);
    text-transform: uppercase;
  }

  .value {
    font-size: 1.5rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    letter-spacing: var(--tracking-tight);
    line-height: var(--leading-tight);
  }

  .note {
    color: var(--color-text-muted);
    font-size: var(--size-small);
    font-weight: 400;
    line-height: var(--leading-dense);
  }
</style>
