<!-- A sign-in step on a card of its own in the middle of the page: the logo, the step's one main heading, and its form. -->
<script lang="ts">
  import {asset} from '$app/paths';
  import type {Snippet} from 'svelte';

  interface Props {
    title: string;
    children: Snippet;
  }

  const {title, children}: Props = $props();
</script>

<div class="card">
  <img src={asset('favicon.svg')} alt="" width="48" height="48" />
  <h1>{title}</h1>
  {@render children()}
</div>

<style>
  .card {
    inline-size: 100%;
    max-inline-size: 28rem;
    margin-inline: auto;
    padding: var(--space-5) var(--space-4) var(--space-4);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-large);
    background: var(--color-surface);
    box-shadow: var(--shadow-raised);
  }

  img {
    display: block;
    margin: 0 auto var(--space-2);
  }

  h1 {
    margin-block-end: var(--space-1);
    text-align: center;
  }

  .card > :global(h1 + p:not([role='alert'])) {
    color: var(--color-text-muted);
    text-align: center;
  }

  .card > :global(h1 + p:not([role='alert'], :last-child)) {
    margin-block-end: var(--space-4);
  }

  .card > :global(h1 + [role='alert']) {
    margin-block-start: var(--space-3);
  }

  .card > :global(h2) {
    margin-block: 0 var(--space-0-5);
    font-size: var(--size-text);
  }

  .card > :global(:is(p, form)) {
    max-inline-size: none;
  }

  .card > :global(h2 + p) {
    color: var(--color-text-muted);
    font-size: var(--size-small);
    line-height: var(--leading-dense);
  }

  /* The form's one button runs the card's width, under its field. */
  .card :global(form button) {
    inline-size: 100%;
  }

  .card > :global(:last-child) {
    margin-block-end: 0;
  }

  @media (width < 48rem) {
    .card {
      padding: var(--space-4) var(--space-2) var(--space-3);
    }
  }
</style>
