<!-- A list of entries on an event's page, such as who registered or the judge calls, one row each, named by its panel's heading. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** The id of the heading that names the list. */
    labelledby: string;
    /** Each entry in its own `li`. */
    children: Snippet;
  }

  const {labelledby, children}: Props = $props();
</script>

<ul aria-labelledby={labelledby} class="entries">
  {@render children()}
</ul>

<style>
  .entries {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entries > :global(li) {
    margin: 0;
    padding-block: var(--space-1-5);
  }

  .entries > :global(li:first-child) {
    padding-block-start: 0;
  }

  .entries > :global(li:last-child) {
    padding-block-end: 0;
  }

  .entries > :global(li + li) {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .entries :global(p) {
    margin-block-end: var(--space-1);
  }
</style>
