<!-- Estimates as purple bars, each with the line of its 95% interval and its value written beside it, and a table of the same numbers. -->
<script lang="ts" module>
  import type {Estimate} from '#lib/statistics.ts';

  /** One bar: what it is, and its estimate with the interval around it. */
  export interface Bar {
    label: string;
    estimate: Estimate;
    /** What the table's last column says of this bar, where the chart has one. */
    note?: string;
  }
</script>

<script lang="ts">
  import {number, percent, t} from '#lib/words.ts';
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
    /** What each bar measures, such as a win rate; a share or a mean unless named. */
    measure?: string;
    /** The heading of a last column of the table, which gives each bar's note. */
    notes?: string;
  }

  const {
    id,
    title,
    description,
    column,
    counted,
    bars,
    share = true,
    measure,
    notes,
  }: Props = $props();
  const measured = $derived(
    measure ?? (share ? t('chart.share') : t('chart.mean')),
  );

  // A share is drawn on a scale from 0 to 1; a number of turns from 0 to the
  // whole number at or above the highest end of any interval, so the scale's
  // ticks read as round numbers.
  const top = $derived(
    share
      ? 1
      : Math.ceil(
          Math.max(
            1,
            ...bars.flatMap(({estimate}) =>
              [estimate.value, estimate.high].filter(Number.isFinite),
            ),
          ),
        ),
  );
  const exact = $derived(bars.some(bar => bar.estimate.exact !== undefined));

  const shown = (value: number) => (share ? percent(value) : number(value));
  // Each bar is drawn on a scale of 100, stretched to the width it is given.
  const x = (value: number) => (value / top) * 100;
</script>

<figure class="chart" aria-labelledby="{id}-title">
  <figcaption id="{id}-title">{title}</figcaption>
  <p id="{id}-description" class="small description">{description}</p>
  <div
    class="plot"
    role="img"
    aria-labelledby="{id}-title"
    aria-describedby="{id}-description"
  >
    <div class="row scale">
      <span class="ticks">
        <span>{shown(0)}</span>
        <span>{shown(top / 2)}</span>
        <span>{shown(top)}</span>
      </span>
    </div>
    {#each bars as bar (bar.label)}
      {@const {value, low, high} = bar.estimate}
      <div class="row">
        <span class="label">{bar.label}</span>
        <!-- Stretched to its row, so its lines keep their own width as it stretches. -->
        <svg viewBox="0 0 100 10" preserveAspectRatio="none" aria-hidden="true">
          {#each [25, 50, 75] as at (at)}
            <line
              x1={at}
              x2={at}
              y1="0"
              y2="10"
              class="grid"
              vector-effect="non-scaling-stroke"
            />
          {/each}
          {#if Number.isFinite(value)}
            <rect x="0" y="2" width={x(value)} height="6" class="bar" />
          {/if}
          {#if Number.isFinite(low) && Number.isFinite(high)}
            {#each [[x(low), x(high), 5, 5], [x(low), x(low), 3, 7], [x(high), x(high), 3, 7]] as [x1, x2, y1, y2], at (at)}
              <line
                {x1}
                {x2}
                {y1}
                {y2}
                class="interval"
                vector-effect="non-scaling-stroke"
              />
            {/each}
          {/if}
        </svg>
        <span class="value">{shown(value)}</span>
      </div>
    {/each}
  </div>
  <p class="legend small" aria-hidden="true">
    <span>
      <span class="swatch"></span>{measured}
    </span>
    <span><span class="whisker"></span>{t('chart.interval')}</span>
  </p>
  <Scrolling labelledby="{id}-title">
    <table aria-labelledby="{id}-title">
      <thead>
        <tr>
          <th scope="col">{column}</th>
          <th scope="col" class="number">{counted}</th>
          <th scope="col" class="number">{measured}</th>
          <th scope="col" class="number">{t('chart.interval')}</th>
          {#if exact}
            <th scope="col" class="number">{t('chart.exact')}</th>
          {/if}
          {#if notes}
            <th scope="col" class="number">{notes}</th>
          {/if}
        </tr>
      </thead>
      <tbody>
        {#each bars as { label, estimate, note } (label)}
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
            {#if notes}
              <td class="number">{note ?? t('value.none')}</td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</figure>

<style>
  /* A chart may sit in a grid or a flex row, so its table scrolls inside it rather than widening it. */
  .chart {
    min-inline-size: 0;
    margin: 0 0 var(--space-3);
    padding: var(--space-2);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  figcaption {
    font-weight: 650;
    line-height: var(--leading-heading);
  }

  .description {
    margin-block: var(--space-0-5) var(--space-2);
  }

  .plot {
    display: grid;
    gap: var(--space-0-5);
  }

  /* Each row: what the bar is, the bar, and its value; the scale's ticks sit over the bars. */
  .row {
    display: grid;
    grid-template-areas: 'label bar value';
    grid-template-columns: minmax(6rem, 11rem) minmax(0, 1fr) 4.5rem;
    align-items: center;
    gap: var(--space-1-5);
    font-size: var(--size-small);
  }

  .label {
    grid-area: label;
    min-inline-size: 0;
  }

  svg {
    grid-area: bar;
    display: block;
    inline-size: 100%;
    block-size: 1.5rem;
    border-radius: var(--radius-small);
    background: var(--color-shade);
  }

  .value {
    grid-area: value;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: end;
  }

  .ticks {
    grid-area: bar;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-variant-numeric: tabular-nums;
  }

  .ticks > :last-child {
    text-align: end;
  }

  .grid {
    stroke: var(--color-line);
    stroke-width: 1;
  }

  .bar {
    fill: var(--chart-1);
  }

  .interval {
    stroke: var(--color-text);
    stroke-width: 2;
  }

  /* The scale runs from the start of the line, so a right-to-left page draws its bars from the right. */
  :global([dir='rtl']) svg {
    transform: scaleX(-1);
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-0-5) var(--space-2);
    margin-block: var(--space-1-5);
  }

  .legend > span {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
  }

  .swatch {
    inline-size: 1rem;
    block-size: 0.625rem;
    border-radius: 0.125rem;
    background: var(--chart-1);
  }

  .whisker {
    inline-size: 1rem;
    block-size: 0.5rem;
    border-inline: 0.125rem solid var(--color-text);
    background: linear-gradient(var(--color-text), var(--color-text)) center /
      100% 0.125rem no-repeat;
  }

  .chart :global(.table) {
    margin: var(--space-1) 0 0;
    box-shadow: none;
  }

  /* On a narrow screen the label and value share a line, with the bar under them. */
  @media (width < 36rem) {
    .row {
      grid-template-areas:
        'label value'
        'bar bar';
      grid-template-columns: minmax(0, 1fr) auto;
      gap: 0 var(--space-1);
    }
  }
</style>
