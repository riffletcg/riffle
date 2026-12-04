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

{#if data.shown?.kind === 'list'}
  {@const list = data.shown}
  <h1>{list.name}</h1>
  <p class="small">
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
