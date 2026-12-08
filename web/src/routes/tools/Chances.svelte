<!-- A calculator's chances as a chart of one of their columns and a table of every column, each chance as a percentage and exactly. -->
<script lang="ts" module>
  import type {Exact} from 'riffle-core';
  import {percent, t} from '#lib/words.ts';

  /** Writes a chance as a percentage; one the core could not define, because it is a share of nothing, says so. */
  export const chanceText = (exact?: Exact) =>
    exact ? percent(exact.value) : t('tools.notDefined');

  /** A row of the table: what it is about, and its values, a count or a chance each. */
  export interface Row {
    label: string;
    values: Array<number | Exact | undefined>;
  }
</script>

<script lang="ts">
  import BarList from '#lib/components/BarList.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {number} from '#lib/words.ts';

  interface Props {
    /** What the chart shows, which titles the panel and names the chart. */
    title: string;
    /** The heading of the rows' own column, and of each value's. */
    columns: string[];
    rows: Row[];
    /** The value the chart draws, by its place in a row's values. */
    charted: number;
  }

  const {title, columns, rows, charted}: Props = $props();
  const id = $props.id();

  const chance = (value: Row['values'][number]) =>
    typeof value === 'object' ? value : undefined;
</script>

<Panel {title} id="{id}-title">
  <BarList
    label={title}
    max={1}
    bars={rows.map(row => {
      const shown = chance(row.values[charted]);
      return {
        label: row.label,
        value: shown?.value ?? 0,
        text: chanceText(shown),
      };
    })}
  />
  <p class="small">{t('tools.chartHow')}</p>
</Panel>
<Scrolling labelledby="{id}-title">
  <table>
    <thead>
      <tr>
        {#each columns as column, at (at)}
          <th scope="col" class={{number: at > 0}}>{column}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as row (row.label)}
        <tr>
          <th scope="row">{row.label}</th>
          {#each row.values as value, at (at)}
            {@const exact = chance(value)}
            <td class="number">
              {#if typeof value === 'number'}
                {number(value)}
              {:else if exact}
                {chanceText(exact)}
                <span class="exact">
                  {t('tools.exact', {
                    numerator: number(exact.numerator),
                    denominator: number(exact.denominator),
                  })}
                </span>
              {:else}
                {t('tools.notDefined')}
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</Scrolling>

<style>
  th[scope='row'] {
    white-space: nowrap;
  }

  .exact {
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    overflow-wrap: anywhere;
  }
</style>
