<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** The id of the heading or caption that names what scrolls. */
    labelledby: string;
    children: Snippet;
  }

  const {labelledby, children}: Props = $props();
</script>

<!-- A table wider than a narrow screen scrolls inside this box, and the keyboard must reach it to scroll it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="table" role="region" aria-labelledby={labelledby} tabindex="0">
  {@render children()}
</div>
