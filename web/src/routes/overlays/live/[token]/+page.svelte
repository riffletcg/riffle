<script lang="ts">
  import {invalidateAll} from '$app/navigation';
  import Head from '#lib/components/Head.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {games, isGame} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  // The overlay is read again as often as the service allows, for as long as it is open.
  $effect(() => {
    const next = setTimeout(invalidateAll, data.refresh * 1000);
    return () => clearTimeout(next);
  });
</script>

<Head
  title={t('layout.title', {page: t('overlay.title')})}
  description={t('overlay.description')}
/>
<svelte:head>
  <meta name="robots" content="noindex" />
  <noscript>
    <meta http-equiv="refresh" content={String(data.refresh)} />
  </noscript>
</svelte:head>

<div class="overlay">
  {#if data.shown?.kind === 'list'}
    {@const list = data.shown}
    <h1>{list.name}</h1>
    <p class="meta">
      {isGame(list.game)
        ? t('overlay.listOf', {
            game: t(games[list.game].name),
            updated: list.updated,
          })
        : t('overlay.updated', {updated: list.updated})}
    </p>
    {#each list.sections as section (section.section)}
      <h2>{section.section}</h2>
      <ul>
        {#each section.entries as entry, at (at)}
          <li>{t('overlay.line', {count: entry.count, name: entry.name})}</li>
        {/each}
      </ul>
    {:else}
      <p>{t('overlay.empty')}</p>
    {/each}
  {:else if data.shown?.kind === 'draft'}
    {@const draft = data.shown}
    <h1>
      {draft.done
        ? t('overlay.draftDone')
        : t('overlay.draft', {round: draft.round ?? 0, pick: draft.pick ?? 0})}
    </h1>
    {#if !draft.done}
      <h2>{t('overlay.pack', {count: draft.pack.length})}</h2>
      <ul>
        {#each draft.pack as name, at (at)}
          <li>{name}</li>
        {/each}
      </ul>
    {/if}
    <h2>{t('overlay.pool', {count: draft.pool.length})}</h2>
    <ol>
      {#each draft.pool as name, at (at)}
        <li>{name}</li>
      {/each}
    </ol>
  {:else}
    <h1>{t('overlay.title')}</h1>
    {#if data.problem}
      <Refusal problem={data.problem} />
    {:else}
      <p>{t('overlay.off')}</p>
    {/if}
  {/if}
</div>

<style>
  /*
   * A broadcast tool lays the page over video, so the words sit on a solid
   * card of their own, in large, heavy type that reads at a glance.
   */
  .overlay {
    inline-size: fit-content;
    min-inline-size: min(100%, 20rem);
    max-inline-size: 28rem;
    padding: var(--space-3);
    border-radius: var(--radius-large);
    background: var(--color-surface);
    box-shadow: var(--shadow-overlay);
  }

  h1 {
    margin: 0 0 var(--space-1);
    font-size: var(--size-title);
  }

  .meta {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  h2 {
    margin-block: var(--space-3) var(--space-1);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  ul,
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* The cards taken keep their numbers, which are the order they were picked in. */
  ol {
    padding-inline-start: var(--space-3);
    list-style: decimal;
  }

  li {
    margin: 0;
    padding-block: var(--space-0-5);
    border-block-start: 0.0625rem solid var(--color-line);
    font-size: var(--size-lead);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: var(--leading-heading);
  }

  .overlay > :global(:last-child) {
    margin-block-end: 0;
  }
</style>
