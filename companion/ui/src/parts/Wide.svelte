<script lang="ts">
  import type {Snippet} from 'svelte';

  /**
   * A table with its caption. A table too wide for the window scrolls sideways
   * inside its own frame, and the frame takes the keyboard's focus so that it
   * can be scrolled without a mouse.
   */
  const {caption, children}: {caption: string; children: Snippet} = $props();
  const id = $props.id();
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="table" role="region" aria-labelledby={id} tabindex="0">
  <table>
    <caption {id}>{caption}</caption>
    {@render children()}
  </table>
</div>
