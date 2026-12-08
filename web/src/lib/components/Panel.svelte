<!-- A titled section of a page drawn as a card, such as a group of facts or a table. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    title?: string;
    /** The level of the title's heading: 2 for a part of the page, 3 for a part of a part. */
    level?: 2 | 3;
    /** An id for the heading, so that a table or a link can name it. */
    id?: string;
    /** Buttons or links at the right of the title. */
    actions?: Snippet;
    /** Whether the content runs to the panel's edges, as a table or a list of rows does. */
    flush?: boolean;
    children: Snippet;
  }

  const {
    title,
    level = 2,
    actions,
    flush = false,
    children,
    ...rest
  }: Props = $props();
  const own = $props.id();
  const id = $derived(rest.id ?? own);
</script>

<section class="panel">
  {#if title || actions}
    <div class="head">
      {#if title}
        <svelte:element this={`h${level}`} {id}>{title}</svelte:element>
      {/if}
      {@render actions?.()}
    </div>
  {/if}
  <div class="body" class:flush>
    {@render children()}
  </div>
</section>

<style>
  .panel {
    margin-block-end: var(--space-3);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-2);
    min-block-size: 3.25rem;
    padding: var(--space-1) var(--space-2);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .head > :global(h2),
  .head > :global(h3) {
    margin: 0;
    font-size: var(--size-text);
    font-weight: 650;
  }

  .body {
    padding: var(--space-2);
  }

  .body > :global(:last-child) {
    margin-block-end: 0;
  }

  /* A table, a list of rows, or a box of facts inside runs to the edges without a frame of its own. */
  .flush {
    padding: 0;
  }

  .flush > :global(:is(.table, dl, pre)) {
    margin: 0;
    border: 0;
    border-radius: 0 0 var(--radius) var(--radius);
    box-shadow: none;
  }
</style>
