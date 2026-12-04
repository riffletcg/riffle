<script lang="ts">
  import {page} from '$app/state';
  import {problemWords, type Problem} from '#lib/problems.ts';
  import {coreText} from '#lib/words.ts';
  import Message from './Message.svelte';

  interface Props {
    /** Why something was refused or failed. */
    problem: Problem;
    /** A name for the paragraph, so that a field can point to it. */
    id?: string;
  }

  const {problem, id}: Props = $props();

  const words = $derived(problemWords(problem));
  // A code the site has no words for may be one of the core's, which has its own.
  const theCore = $derived(
    words.id === 'problem.request.failed' &&
      page.data.messages.hasCore(problem.code),
  );
</script>

<p class="refusal" {id} role="alert">
  {#if theCore}
    {coreText(problem.code, problem.params)}
  {:else}
    <Message id={words.id} values={words.values} />
  {/if}
</p>

<style>
  .refusal {
    padding-inline-start: var(--space-2);
    border-inline-start: 0.25rem solid var(--color-text);
    font-weight: bold;
  }
</style>
