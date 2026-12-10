<!-- A deck's curve as purple columns, each with its count above and its value below, read out as a list of sentences. -->
<script lang="ts">
  import {t} from '#lib/words.ts';

  interface Props {
    /** What the columns show, which names the list for a screen reader. */
    label: string;
    /** The name of the value counted, such as "Mana value". */
    field: string;
    columns: Array<{label: string; count: number}>;
  }

  const {label, field, columns}: Props = $props();

  const top = $derived(Math.max(1, ...columns.map(column => column.count)));
</script>

<ul class="curve" aria-label={label}>
  {#each columns as column (column.label)}
    <li>
      <span class="count" aria-hidden="true">{column.count}</span>
      <!-- Drawn as a picture so the page's policy, which forbids inline styles, allows its height. -->
      <svg viewBox="0 0 1 100" preserveAspectRatio="none" aria-hidden="true">
        <rect
          y={100 - (column.count / top) * 100}
          width="1"
          height={(column.count / top) * 100}
        />
      </svg>
      <span class="value" aria-hidden="true">{column.label}</span>
      <span class="visually-hidden">
        {t('deck.curve.column', {
          count: column.count,
          field,
          value: column.label,
        })}
      </span>
    </li>
  {/each}
</ul>

<style>
  .curve {
    display: grid;
    grid-auto-columns: minmax(0, 3.5rem);
    grid-auto-flow: column;
    gap: var(--space-1);
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    margin: 0;
    text-align: center;
  }

  .count {
    font-size: var(--size-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  svg {
    display: block;
    inline-size: 100%;
    block-size: 6rem;
    border-block-end: 0.125rem solid var(--color-line-strong);
  }

  rect {
    fill: var(--chart-1);
  }

  .value {
    padding-block-start: var(--space-0-5);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-variant-numeric: tabular-nums;
  }
</style>
