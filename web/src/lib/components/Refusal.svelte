<!-- Why something was refused or failed, as a note in the tone for harm that a screen reader says at once. -->
<script lang="ts">
  import {page} from '$app/state';
  import {problemWords, type Problem} from '#lib/problems.ts';
  import {coreText} from '#lib/words.ts';
  import Callout from './Callout.svelte';
  import Message from './Message.svelte';

  interface Props {
    /** Why something was refused or failed; several reasons are said one after another. */
    problem: Problem | Problem[];
    /** A name for the note, so that a field can point to it. */
    id?: string;
    /**
     * Whether a screen reader says the note at once. A note that follows what
     * is being typed is said by a status region around it instead, so that it
     * does not interrupt each keystroke.
     */
    alert?: boolean;
  }

  const {problem, id, alert = true}: Props = $props();

  const shown = $derived(
    [problem].flat().map(each => {
      const words = problemWords(each, page.data.messages);
      // A code the site has no words for may be one of the core's, which has its own.
      const theCore =
        words.id === 'problem.request.failed' &&
        page.data.messages.hasCore(each.code);
      return {words, core: theCore ? coreText(each.code, each.params) : null};
    }),
  );
</script>

<Callout tone="bad" icon="alert" {id} role={alert ? 'alert' : undefined}>
  {#each shown as { words, core }, at (at)}
    <p>
      {#if core !== null}
        {core}
      {:else}
        <Message id={words.id} values={words.values} />
      {/if}
    </p>
  {/each}
</Callout>
