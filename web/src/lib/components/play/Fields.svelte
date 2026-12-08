<!-- The fields of a form laid out in columns that fold into one on a narrow screen; a field with class `wide` takes a whole row. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** Each field in its own element, with its label. */
    children: Snippet;
  }

  const {children}: Props = $props();
</script>

<div class="fields">
  {@render children()}
</div>

<style>
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 14rem), 1fr));
    align-items: end;
    gap: var(--space-2) var(--space-3);
    margin-block-end: var(--space-2);
  }

  .fields > :global(*) {
    min-inline-size: 0;
  }

  .fields > :global(.wide) {
    grid-column: 1 / -1;
  }

  .fields :global(:is(input, select, textarea)) {
    margin: 0;
    max-inline-size: none;
  }

  .fields :global(textarea) {
    min-block-size: 8rem;
  }

  .fields :global(p) {
    margin-block-end: var(--space-1);
  }
</style>
