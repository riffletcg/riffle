<!-- One price by day as a purple line, its range and days written at its edges, its numbers said in words and listed in a table. -->
<script lang="ts">
  import {t} from '#lib/words.ts';
  import Scrolling from '../Scrolling.svelte';
  import {amount} from './amount.ts';

  interface Props {
    /** The chart's id, which its caption, description, and table are named from. */
    id: string;
    title: string;
    currency: string;
    /** Each day's price, oldest first. */
    days: Array<{date: string; amount: number}>;
  }

  const {id, title, currency, days}: Props = $props();

  const amounts = $derived(days.map(day => day.amount));
  const low = $derived(Math.min(...amounts));
  const high = $derived(Math.max(...amounts));
  const first = $derived(Date.parse(days[0].date));
  const last = $derived(Date.parse(days.at(-1)!.date));

  // The line is drawn on a box 100 wide and 40 high, stretched to the width
  // it is given; a flat line, or a single day, sits in the middle.
  const x = (date: string) =>
    last === first ? 50 : ((Date.parse(date) - first) / (last - first)) * 100;
  const y = (value: number) =>
    high === low ? 20 : 38 - ((value - low) / (high - low)) * 36;
  const points = $derived(
    days.map(day => `${x(day.date)},${y(day.amount)}`).join(' '),
  );
  const day = (date: string | number) => t('set.day', {day: new Date(date)});
</script>

<figure class="chart" aria-labelledby="{id}-title">
  <figcaption id="{id}-title">{title}</figcaption>
  <p id="{id}-description" class="small description">
    {t('prices.chart.description', {
      count: days.length,
      first: new Date(first),
      last: new Date(last),
      low: amount(low, currency),
      high: amount(high, currency),
      latest: amount(days.at(-1)!.amount, currency),
    })}
  </p>
  <div
    class="plot"
    role="img"
    aria-labelledby="{id}-title"
    aria-describedby="{id}-description"
  >
    <span class="high">{amount(high, currency)}</span>
    <!-- Stretched to its box, so its line keeps its own width as it stretches. -->
    <svg viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true">
      {#each [2, 20, 38] as at (at)}
        <line
          x1="0"
          x2="100"
          y1={at}
          y2={at}
          class="grid"
          vector-effect="non-scaling-stroke"
        />
      {/each}
      {#if days.length > 1}
        <polyline {points} class="line" vector-effect="non-scaling-stroke" />
      {:else}
        <line
          x1={x(days[0].date)}
          x2={x(days[0].date)}
          y1={y(days[0].amount)}
          y2={y(days[0].amount)}
          class="dot"
          vector-effect="non-scaling-stroke"
        />
      {/if}
    </svg>
    <span class="low">{amount(low, currency)}</span>
    <span class="days">
      <span>{day(first)}</span>
      <span>{day(last)}</span>
    </span>
  </div>
  <details>
    <summary>{t('prices.numbers')}</summary>
    <Scrolling labelledby="{id}-title">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('prices.day')}</th>
            <th scope="col" class="number">{t('prices.price')}</th>
          </tr>
        </thead>
        <tbody>
          {#each days as each (each.date)}
            <tr>
              <th scope="row">{day(each.date)}</th>
              <td class="number">{amount(each.amount, currency)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </details>
</figure>

<style>
  /* A chart may sit in a grid, so its table scrolls inside it rather than widening it. */
  .chart {
    min-inline-size: 0;
    margin: 0;
    padding: var(--space-2);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
  }

  figcaption {
    font-weight: 650;
    line-height: var(--leading-heading);
  }

  .description {
    margin-block: var(--space-0-5) var(--space-1-5);
  }

  /* The amounts sit at the line's top and bottom edges, the days under its ends. */
  .plot {
    display: grid;
    grid-template-areas:
      'high svg'
      'low svg'
      '. days';
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: 1fr 1fr auto;
    gap: 0 var(--space-1);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-variant-numeric: tabular-nums;
  }

  .high {
    grid-area: high;
    align-self: start;
  }

  .low {
    grid-area: low;
    align-self: end;
  }

  svg {
    grid-area: 1 / 2 / 3 / 3;
    display: block;
    inline-size: 100%;
    block-size: 6rem;
    border-radius: var(--radius-small);
    background: var(--color-shade);
  }

  .days {
    grid-area: days;
    display: flex;
    justify-content: space-between;
    gap: var(--space-1);
  }

  .grid {
    stroke: var(--color-line);
    stroke-width: 1;
  }

  .line {
    fill: none;
    stroke: var(--chart-1);
    stroke-width: 2.5;
    stroke-linejoin: round;
  }

  .dot {
    stroke: var(--chart-1);
    stroke-width: 8;
    stroke-linecap: round;
  }

  /* Time runs from the start of the line, so a right-to-left page draws it from the right. */
  :global([dir='rtl']) svg {
    transform: scaleX(-1);
  }

  details {
    margin-block-start: var(--space-1-5);
    font-size: var(--size-small);
  }

  summary {
    cursor: pointer;
    color: var(--color-link);
  }

  .chart :global(.table) {
    margin: var(--space-1) 0 0;
    box-shadow: none;
  }
</style>
