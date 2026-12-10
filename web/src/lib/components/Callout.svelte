<!-- A note set apart from the text around it, such as a page's summary or a refusal: its tone's mark, and words on a tint of its tone. -->
<script lang="ts">
  import type {Snippet} from 'svelte';
  import {marks, type Tone} from './Badge.svelte';
  import Icon, {type IconName} from './Icon.svelte';

  interface Props {
    tone?: Tone;
    /** A drawing in place of the tone's own mark. */
    icon?: IconName;
    /** A name for the note, so that a field can point to it. */
    id?: string;
    /** `alert` when the note appears because something just failed. */
    role?: 'alert';
    /** Whether the note is a line about the state of a tool beside it, set small, rather than a part of the page. */
    compact?: boolean;
    children: Snippet;
  }

  const {
    tone = 'brand',
    icon,
    id,
    role,
    compact = false,
    children,
  }: Props = $props();
</script>

<div class="callout tone-{tone}" class:compact {id} {role}>
  <Icon name={icon ?? marks[tone]} size={compact ? 18 : 20} />
  <div class="text">{@render children()}</div>
</div>

<style>
  .callout {
    display: flex;
    gap: var(--space-1-5);
    max-inline-size: var(--measure);
    margin-block-end: var(--space-3);
    padding: var(--space-2) var(--space-3) var(--space-2) var(--space-2);
    border-inline-start: 0.25rem solid var(--ink);
    border-radius: var(--radius-small);
    background: var(--tint);
  }

  .callout > :global(.icon) {
    flex: none;
    margin-block-start: 0.125rem;
    color: var(--ink);
  }

  .text > :global(:last-child) {
    margin-block-end: 0;
  }

  .text > :global(p:first-child) {
    font-weight: 600;
  }

  .compact {
    gap: var(--space-1);
    max-inline-size: none;
    margin-block-end: var(--space-1-5);
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-1-5);
    font-size: var(--size-small);
  }

  .compact > :global(.icon) {
    margin-block-start: 0.0625rem;
  }

  .compact .text > :global(p:first-child) {
    font-weight: 500;
  }
</style>
