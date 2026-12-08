<!-- Terms and their values, each value as someone wrote it, laid out in two columns that fold into one on a phone. -->
<script lang="ts">
  interface Props {
    /** Each term and its value; a value that is a number to quote is set as code. */
    facts: Array<{term: string; value: string; code?: boolean}>;
  }

  const {facts}: Props = $props();
</script>

<dl>
  {#each facts as fact (fact.term)}
    <dt>{fact.term}</dt>
    <dd>
      {#if fact.code}
        <code>{fact.value}</code>
      {:else}
        <bdi>{fact.value}</bdi>
      {/if}
    </dd>
  {/each}
</dl>

<style>
  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--space-0-5) var(--space-2);
    margin-block: var(--space-1) var(--space-1-5);
    font-size: var(--size-small);
  }

  dt {
    color: var(--color-text-muted);
    font-weight: 600;
  }

  dd {
    margin: 0;
  }

  /* An address keeps the lines it was written in. */
  bdi {
    white-space: pre-wrap;
  }

  @media (width < 36rem) {
    dl {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
