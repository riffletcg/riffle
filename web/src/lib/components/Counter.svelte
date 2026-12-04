<script lang="ts">
  import {t} from '#lib/words.ts';

  interface Props {
    /** What is counted, which each button names to a screen reader. */
    name: string;
    count: number;
    /** Called with the change: one more, one fewer, or every copy taken away. */
    onchange: (by: number) => void;
    /** Whether a button takes every copy away at once. */
    removable?: boolean;
  }

  const {name, count, onchange, removable = false}: Props = $props();

  // Each button's name starts with the words it shows, so a person who speaks
  // to the computer can say what they see.
  const named = $derived(` ${name}`);
</script>

<button type="button" class="quiet" onclick={() => onchange(1)}>
  +1<span class="visually-hidden">{named}</span>
</button>
<button type="button" class="quiet" onclick={() => onchange(-1)}>
  −1<span class="visually-hidden">{named}</span>
</button>
{#if removable}
  <button type="button" class="quiet" onclick={() => onchange(-count)}>
    {t('counter.remove')}<span class="visually-hidden">{named}</span>
  </button>
{/if}

<style>
  button {
    min-inline-size: 2.75rem;
  }
</style>
