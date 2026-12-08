<!-- A short status beside a thing, such as a card's legality: its words and drawing carry the meaning, and its colour repeats it. -->
<script lang="ts" module>
  import type {IconName} from './Icon.svelte';

  export type Tone = 'good' | 'bad' | 'warning' | 'info' | 'neutral' | 'brand';

  /** Each tone's drawing: a shape of its own, so the tone is told apart without colour. */
  export const marks: Record<Tone, IconName> = {
    good: 'check',
    bad: 'close',
    warning: 'warning',
    info: 'info',
    neutral: 'dot',
    brand: 'dot',
  };
</script>

<script lang="ts">
  import type {Snippet} from 'svelte';
  import Icon from './Icon.svelte';

  interface Props {
    tone?: Tone;
    children: Snippet;
  }

  const {tone = 'neutral', children}: Props = $props();
</script>

<span class="badge tone-{tone}">
  <Icon name={marks[tone]} size={14} />
  {@render children()}
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 0.3125rem;
    padding: 0.125rem 0.5rem 0.125rem 0.375rem;
    border-radius: var(--radius-pill);
    background: var(--tint);
    color: var(--ink);
    font: 600 var(--size-xs) / 1.5 var(--font-text);
    white-space: nowrap;
    vertical-align: 0.0625em;
  }

  .badge :global(.icon) {
    stroke-width: 2.5;
  }
</style>
