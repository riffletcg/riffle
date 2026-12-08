<!-- Labelled horizontal bars in the brand's purple, for shares and curves, each with its value written beside it. -->
<script lang="ts" module>
  export interface Bar {
    label: string;
    value: number;
    /** The value as the reader should see it, such as "32%"; the number itself when left out. */
    text?: string;
  }
</script>

<script lang="ts">
  import {page} from '$app/state';

  interface Props {
    /** What the bars show, which names the list for a screen reader. */
    label: string;
    bars: Bar[];
    /** The value of a full bar; the largest value when left out. */
    max?: number;
  }

  const {label, bars, max}: Props = $props();

  const top = $derived(max ?? Math.max(0, ...bars.map(bar => bar.value)));
  const length = (value: number) =>
    top > 0 ? Math.min(100, Math.max(0, (value / top) * 100)) : 0;
  const written = (bar: Bar) =>
    bar.text ??
    new Intl.NumberFormat(page.data.messages.locale).format(bar.value);
</script>

<ul class="bars" aria-label={label}>
  {#each bars as bar (bar.label)}
    <li>
      <span class="label">{bar.label}</span>
      <span class="value">{written(bar)}</span>
      <!-- Drawn as a picture so the page's policy, which forbids inline styles, allows its length. -->
      <svg viewBox="0 0 100 1" preserveAspectRatio="none" aria-hidden="true">
        <rect width="100" height="1" class="track" />
        <rect width={length(bar.value)} height="1" class="fill" />
      </svg>
    </li>
  {/each}
</ul>

<style>
  .bars {
    display: grid;
    gap: var(--space-1);
    max-inline-size: none;
    margin-block-end: var(--space-3);
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-areas: 'label bar value';
    grid-template-columns: minmax(6rem, 12rem) 1fr minmax(3rem, auto);
    align-items: center;
    gap: var(--space-1-5);
    margin: 0;
    font-size: var(--size-small);
  }

  .label {
    grid-area: label;
    min-inline-size: 0;
  }

  .value {
    grid-area: value;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: end;
  }

  svg {
    grid-area: bar;
    display: block;
    inline-size: 100%;
    block-size: 0.625rem;
    border-radius: var(--radius-pill);
  }

  .track {
    fill: var(--color-sunken);
  }

  .fill {
    fill: var(--chart-1);
  }

  /* On a narrow screen the label and value share a line, with the bar under them. */
  @media (width < 36rem) {
    li {
      grid-template-areas:
        'label value'
        'bar bar';
      grid-template-columns: 1fr auto;
      gap: var(--space-0-5) var(--space-1);
    }
  }
</style>
