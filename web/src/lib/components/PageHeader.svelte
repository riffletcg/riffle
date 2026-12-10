<!-- The top of a page: what it belongs to, its one main heading, a sentence about it, and its actions. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** A word or two above the title saying what the page belongs to, such as a game's name. */
    eyebrow?: string;
    title: string;
    subtitle?: string;
    /** Buttons or links for what the reader can do with the page, at its right. */
    actions?: Snippet;
    /** What else belongs under the title, such as badges or a card's cost. */
    children?: Snippet;
  }

  const {eyebrow, title, subtitle, actions, children}: Props = $props();
</script>

<div class="page-header">
  <div class="text">
    {#if eyebrow}
      <p class="eyebrow">{eyebrow}</p>
    {/if}
    <h1><bdi>{title}</bdi></h1>
    {#if subtitle}
      <p class="subtitle">{subtitle}</p>
    {/if}
    {@render children?.()}
  </div>
  {#if actions}
    <div class="actions">{@render actions()}</div>
  {/if}
</div>

<style>
  .page-header {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: var(--space-2) var(--space-4);
    margin-block-end: var(--space-4);
    padding-block-end: var(--space-3);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .text {
    flex: 1 1 28rem;
    min-inline-size: 0;
  }

  .eyebrow {
    margin-block-end: var(--space-1);
    color: var(--color-link);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
  }

  .subtitle {
    margin-block: var(--space-1) 0;
    color: var(--color-text-muted);
    font-size: var(--size-lead);
  }

  .text > :global(:last-child:not(h1, .subtitle, .eyebrow)) {
    margin-block-start: var(--space-1-5);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
</style>
