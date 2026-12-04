<script lang="ts">
  import {resolve} from '$app/paths';
  import {replaceState} from '$app/navigation';
  import {page} from '$app/state';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import {hits, loadSearchData, shownAtMost, type Hit} from '#lib/catalog.ts';
  import {loadCore} from '#lib/core.ts';
  import {games} from '#lib/games.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  interface Results {
    hits: Hit[];
    total: number;
    errors: Array<{code: string; params?: Record<string, unknown>}>;
    failed: boolean;
    by: 'service' | 'device';
  }

  // The field starts with the search the page was opened with, and is the reader's from then on.
  let q = $state(page.url.searchParams.get('q') ?? '');
  let searching = $state(false);
  let onDevice = $state<Results>();
  const results = $derived<Results | undefined>(
    onDevice ?? (data.results ? {...data.results, by: 'service'} : undefined),
  );

  /** Searches on this device, with the core, over the game's search dataset. */
  async function search(event: SubmitEvent) {
    if (!data.search) {
      return;
    }
    event.preventDefault();
    searching = true;
    try {
      const [core, rows] = await Promise.all([
        loadCore(),
        loadSearchData(params.game, data.search),
      ]);
      const found = core.search(params.game, q, rows.rows, rows.release);
      const all = hits(found.ids, rows);
      onDevice = {
        hits: all.slice(0, shownAtMost),
        total: all.length,
        errors: found.errors ?? [],
        failed: false,
        by: 'device',
      };
      replaceState(
        resolve(`/[game=game]/search?${new URLSearchParams({q})}`, {
          game: params.game,
        }),
        {},
      );
    } catch {
      onDevice = {hits: [], total: 0, errors: [], failed: true, by: 'device'};
    }
    searching = false;
  }
</script>

<Head
  title={t('layout.title', {page: t('search.title', {game: name})})}
  description={t('search.description', {game: name})}
/>

<h1>{t('search.title', {game: name})}</h1>
<p>{t('search.intro', {example: games[params.game].example})}</p>

<form method="get" role="search" onsubmit={search}>
  <label for="q">{t('search.label')}</label>
  <input
    id="q"
    name="q"
    type="search"
    autocomplete="off"
    spellcheck="false"
    bind:value={q}
  />
  <button disabled={searching}>{t('search.button')}</button>
</form>

<div role="status" aria-live="polite">
  {#if results}
    {#if results.failed}
      <p>{t('search.failed')}</p>
    {:else if results.errors.length}
      <p>{t('search.unreadable')}</p>
    {:else}
      <p>
        {t('search.found', {
          count: results.total,
          shown: shownAtMost,
          more: results.total > shownAtMost ? 'yes' : 'no',
        })}
      </p>
    {/if}
  {/if}
</div>

{#if results?.errors.length}
  <ul class="errors">
    {#each results.errors as error, at (at)}
      <li>{coreText(error.code, error.params)}</li>
    {/each}
  </ul>
{/if}

{#if results?.hits.length}
  <ol class="hits" data-answered-by={results.by}>
    {#each results.hits as hit (hit.item_id)}
      <li>
        <a
          href={resolve('/[game=game]/card/[item]', {
            game: params.game,
            item: hit.item_id,
          })}
        >
          <bdi>{hit.name}</bdi>
        </a>
      </li>
    {/each}
  </ol>
{/if}

<p>
  <a href={resolve('/[game=game]/sets', {game: params.game})}>
    {t('search.sets')}
  </a>
</p>

<GameNotice
  game={params.game}
  releases={data.search ? [`search/${data.search}`] : []}
/>
