<!--
  A part of the account page: a panel with a line that says what the part is
  for, then rows of things, each with what can be done with it on the right,
  and a form below them on a shade of its own.
-->
<script lang="ts">
  import type {Snippet} from 'svelte';
  import Panel from '../Panel.svelte';

  interface Props {
    title: string;
    /** An id for the heading, which a link to this part of the page names. */
    id?: string;
    /** What the part is for. */
    explain: string;
    children: Snippet;
  }

  const {title, id, explain, children}: Props = $props();
</script>

<Panel {title} {id} flush>
  <div class="section">
    <p class="explain">{explain}</p>
    {@render children()}
  </div>
</Panel>

<style>
  .section > :global(.explain),
  .section > :global(.none) {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .section > :global(.explain) {
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .section > :global([role='alert']),
  .section > :global(.callout) {
    max-inline-size: none;
    margin: var(--space-1-5) var(--space-2);
  }

  .section :global(.rows) {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Each row is a thing on the left and what can be done with it on the right. */
  .section :global(.rows > li) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1-5) var(--space-3);
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .section :global(.rows > li + li) {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .section :global(.rows > li > p) {
    flex: 1 1 20rem;
    min-inline-size: 0;
    margin: 0;
  }

  .section :global(.rows strong) {
    margin-inline-end: var(--space-1);
    /* A browser's name for itself has no spaces to break at. */
    overflow-wrap: anywhere;
  }

  .section :global(.detail) {
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-small);
    line-height: var(--leading-dense);
    overflow-wrap: anywhere;
  }

  .section :global(.actions) {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  /* A form below the rows, such as the one that adds another. */
  .section > :global(.add) {
    padding: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
    border-radius: 0 0 var(--radius) var(--radius);
    background: var(--color-shade);
  }

  .section > :global(.add > :last-child) {
    margin-block-end: 0;
  }

  .section :global(.field) {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .section :global(.field input) {
    flex: 1 1 16rem;
    max-inline-size: none;
    margin: 0;
  }
</style>
