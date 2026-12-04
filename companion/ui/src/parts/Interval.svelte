<script lang="ts">
  import type {Known} from '../lib/format.ts';
  import {t} from '../lib/words.ts';

  /** A share and its interval as a dot on a line, on a scale from 0% to 100%. */
  const {words}: {words: Known} = $props();

  const at = (share: number) => 2 + share * 96;
</script>

<svg
  class="interval"
  viewBox="0 0 100 12"
  role="img"
  aria-label={t('record.picture.alt', {
    share: words.share,
    low: words.low,
    high: words.high,
  })}
>
  <path class="scale" d="M2 3V9M98 3V9M2 6H98" fill="none" stroke-width="0.5" />
  <path
    class="range"
    d="M{at(words.marks.low)} 6H{at(words.marks.high)}"
    stroke-width="3"
  />
  <circle
    class="share"
    cx={at(words.marks.value)}
    cy="6"
    r="3.5"
    stroke="var(--color-surface)"
  />
</svg>
