<!-- Where a thing stands, said in a sentence with a mark of its tone, such as a trade that waits for an answer. -->
<script lang="ts">
  import type {Snippet} from 'svelte';
  import {marks, type Tone} from '#lib/components/Badge.svelte';
  import Icon from '#lib/components/Icon.svelte';

  interface Props {
    tone: Tone;
    children: Snippet;
  }

  const {tone, children}: Props = $props();
</script>

<span class="status tone-{tone}">
  <Icon name={marks[tone]} size={16} />
  <span>{@render children()}</span>
</span>

<style>
  .status {
    display: inline-flex;
    align-items: baseline;
    gap: var(--space-0-5);
    color: var(--ink);
    font-size: var(--size-small);
    font-weight: 600;
    line-height: var(--leading-dense);
  }

  .status :global(.icon) {
    flex: none;
    align-self: center;
    stroke-width: 2.5;
  }
</style>
