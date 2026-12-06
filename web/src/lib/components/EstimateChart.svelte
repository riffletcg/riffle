<script lang="ts" module>
  import type {Estimate} from '#lib/statistics.ts';

  /** One bar: what it is, and its estimate with the interval around it. */
  export interface Bar {
    label: string;
    estimate: Estimate;
  }
</script>

<script lang="ts">
  import {page} from '$app/state';
  import {t} from '#lib/words.ts';
  import Scrolling from './Scrolling.svelte';

  interface Props {
    /** The chart's id, which its caption, description, and table are named from. */
    id: string;
    title: string;
    /** What the chart shows and how to read it, in words. */
    description: string;
    /** The heading of the column that names each bar. */
    column: string;
    /** The heading of the column that says what each estimate counted. */
    counted: string;
    bars: Bar[];
    /** Whether each estimate is a share, drawn from 0 to 1, or a number of turns. */
    share?: boolean;
  }

  const {
    id,
    title,
    description,
    column,
    counted,
    bars,
    share = true,
  }: Props = $props();

  // One row of the chart for each bar, with room for its label on the left
  // and its value on the right, in the chart's own units.
  const row = 32;
  const labelWidth = 160;
  const barWidth = 300;
  const width = labelWidth + barWidth + 120;
  const height = $derived(bars.length * row + 8);
  // A share is drawn on a scale from 0 to 1; a number of turns from 0 to the
  // highest end of any interval.
  const top = $derived(
    share
      ? 1
      : Math.max(
          1,
          ...bars.flatMap(({estimate}) =>
            [estimate.value, estimate.high].filter(Number.isFinite),
          ),
        ),
  );
  const exact = $derived(bars.some(bar => bar.estimate.exact !== undefined));

  const shown = (value: number) =>
    Number.isFinite(value)
      ? new Intl.NumberFormat(
          page.data.messages.locale,
          share
            ? {style: 'percent', maximumFractionDigits: 1}
            : {maximumFractionDigits: 2},
        ).format(value)
      : t('value.unknown');
  const x = (value: number) => labelWidth + (value / top) * barWidth;
</script>

<figure aria-labelledby="{id}-title">
  <figcaption id="{id}-title">{title}</figcaption>
  <p id="{id}-description" class="small">{description}</p>
  <svg
    viewBox="0 0 {width} {height}"
    role="img"
    aria-labelledby="{id}-title"
    aria-describedby="{id}-description"
  >
    {#each bars as bar, at (bar.label)}
      {@const y = at * row + 4}
      {@const {value, low, high} = bar.estimate}
      <text
        x={labelWidth - 8}
        y={y + row / 2}
        class="label"
        text-anchor="end"
        dominant-baseline="middle"
      >
        {bar.label}
      </text>
      {#if Number.isFinite(value)}
        <rect
          x={labelWidth}
          y={y + 6}
          width={(value / top) * barWidth}
          height={row - 12}
          class="bar"
        />
      {/if}
      {#if Number.isFinite(low) && Number.isFinite(high)}
        <line
          x1={x(low)}
          x2={x(high)}
          y1={y + row / 2}
          y2={y + row / 2}
          class="interval"
        />
        <line
          x1={x(low)}
          x2={x(low)}
          y1={y + 10}
          y2={y + row - 10}
          class="interval"
        />
        <line
          x1={x(high)}
          x2={x(high)}
          y1={y + 10}
          y2={y + row - 10}
          class="interval"
        />
      {/if}
      <text
        x={x(
          Number.isFinite(high) ? high : Number.isFinite(value) ? value : 0,
        ) + 8}
        y={y + row / 2}
        class="label"
        dominant-baseline="middle"
      >
        {shown(value)}
      </text>
    {/each}
  </svg>
  <Scrolling labelledby="{id}-title">
    <table aria-labelledby="{id}-title">
      <thead>
        <tr>
          <th scope="col">{column}</th>
          <th scope="col" class="number">{counted}</th>
          <th scope="col" class="number">
            {share ? t('chart.share') : t('chart.mean')}
          </th>
          <th scope="col" class="number">{t('chart.interval')}</th>
          {#if exact}
            <th scope="col" class="number">{t('chart.exact')}</th>
          {/if}
        </tr>
      </thead>
      <tbody>
        {#each bars as { label, estimate } (label)}
          <tr>
            <th scope="row">{label}</th>
            <td class="number">
              {estimate.successes === undefined
                ? estimate.n
                : t('chart.ofTotal', {
                    count: estimate.successes,
                    total: estimate.n,
                  })}
            </td>
            <td class="number">{shown(estimate.value)}</td>
            <td class="number">
              {Number.isFinite(estimate.low)
                ? t('chart.range', {
                    low: shown(estimate.low),
                    high: shown(estimate.high),
                  })
                : t('value.unknown')}
            </td>
            {#if exact}
              <td class="number">
                {estimate.exact === undefined
                  ? t('value.none')
                  : shown(estimate.exact)}
              </td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</figure>

<style>
  figure {
    margin: 0 0 var(--space-3);
  }

  figcaption {
    font-weight: bold;
  }

  svg {
    display: block;
    inline-size: 100%;
    block-size: auto;
    margin-block-end: var(--space-2);
  }

  .bar {
    fill: var(--color-brand);
  }

  .interval {
    stroke: var(--color-text);
    stroke-width: 2;
  }

  .label {
    fill: var(--color-text);
    font: 14px var(--font-small);
  }
</style>
