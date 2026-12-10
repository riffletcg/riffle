<!-- A row of fields and buttons above a list or a table, which wraps onto more lines on a narrow screen. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** Each field in its own element, with its label; one with class `grow` takes the spare room. */
    children: Snippet;
  }

  const {children}: Props = $props();
</script>

<div class="toolbar">
  {@render children()}
</div>

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-1-5) var(--space-2);
    margin-block-end: var(--space-3);
    padding: var(--space-1-5) var(--space-2);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  .toolbar > :global(*) {
    flex: 0 1 auto;
    min-inline-size: 0;
  }

  .toolbar > :global(.grow) {
    flex: 1 1 16rem;
  }

  .toolbar :global(:is(input, select, textarea)) {
    margin: 0;
    max-inline-size: none;
  }

  .toolbar :global(label) {
    margin-block-end: var(--space-0-5);
  }
</style>
