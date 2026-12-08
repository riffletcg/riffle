<!-- Why something was refused or failed, as a note in the tone for harm that a screen reader says at once. -->
<script lang="ts">
  import {page} from '$app/state';
  import {problemWords, type Problem} from '#lib/problems.ts';
  import {coreText} from '#lib/words.ts';
  import Callout from './Callout.svelte';
  import Message from './Message.svelte';

  interface Props {
    /** Why something was refused or failed. */
    problem: Problem;
    /** A name for the note, so that a field can point to it. */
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

<Callout tone="bad" icon="alert" {id} role="alert">
  <p>
    {#if theCore}
      {coreText(problem.code, problem.params)}
    {:else}
      <Message id={words.id} values={words.values} />
    {/if}
  </p>
</Callout>
