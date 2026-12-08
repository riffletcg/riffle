<script lang="ts">
  import {rateWords} from '../lib/format.ts';
  import type {Rate} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import Interval from './Interval.svelte';

  /**
   * A rate's cells in a table row: the wins, what was counted, the share won,
   * its interval, and a picture of both. A rate of nothing is not known.
   */
  const {rate}: {rate: Rate} = $props();

  const words = $derived(rateWords(rate));
</script>

<td>{rate.wins}</td>
<td>{words.counted}</td>
{#if words.known}
  <td>{words.share}</td>
  <td>{words.range}</td>
  <td><Interval {words} /></td>
{:else}
  <td colspan="3">{t('record.unknown')}</td>
{/if}
