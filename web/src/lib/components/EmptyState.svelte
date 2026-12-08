<!-- What a page or a panel shows while it has nothing: a drawing, a line saying so, a sentence, and what to do next. -->
<script lang="ts">
  import type {Snippet} from 'svelte';
  import Icon, {type IconName} from './Icon.svelte';

  interface Props {
    title: string;
    /** The level of heading the title is, when the empty state is what a page or section is about. */
    level?: 1 | 2 | 3;
    icon?: IconName;
    /** A sentence or two on why it is empty, or how to fill it. */
    children?: Snippet;
    /** Buttons or links that fill it. */
    actions?: Snippet;
  }

  const {title, level, icon = 'cards', children, actions}: Props = $props();
</script>

<div class="empty">
  <span class="mark"><Icon name={icon} size={24} /></span>
  {#if level}
    <svelte:element this={`h${level}`} class="title">{title}</svelte:element>
  {:else}
    <p class="title">{title}</p>
  {/if}
  {#if children}
    <div class="text">{@render children()}</div>
  {/if}
  {#if actions}
    <div class="actions">{@render actions()}</div>
  {/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    margin-block-end: var(--space-3);
    padding: var(--space-5) var(--space-3);
    border: 0.0625rem dashed var(--color-line-strong);
    border-radius: var(--radius);
    background: var(--color-shade);
    text-align: center;
  }

  .mark {
    display: grid;
    place-items: center;
    inline-size: 3rem;
    block-size: 3rem;
    margin-block-end: var(--space-1-5);
    border-radius: var(--radius-pill);
    background: var(--color-tint);
    color: var(--color-link);
  }

  .title {
    margin-block: 0 var(--space-0-5);
    font-size: var(--size-text);
    font-weight: 650;
  }

  h1.title {
    font-size: var(--size-title);
  }

  .text {
    max-inline-size: 32rem;
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .text > :global(:last-child) {
    margin-block-end: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--space-1);
    margin-block-start: var(--space-2);
  }
</style>
