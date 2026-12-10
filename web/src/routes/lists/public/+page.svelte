<script lang="ts">
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import ListRows from '#lib/components/social/ListRows.svelte';
  import PersonLink from '#lib/components/social/PersonLink.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {games} from '#lib/games.ts';
  import {resolveStatic} from '#lib/paths.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  // The address of another page of the same search or the same game's lists.
  const pageOf = (fields: Record<string, string | undefined>) => {
    const query = new URLSearchParams(
      Object.entries(fields).filter((field): field is [string, string] =>
        Boolean(field[1]),
      ),
    );
    return resolveStatic('/lists/public') + (query.size ? `?${query}` : '');
  };
</script>

<Head
  title={t('layout.title', {page: t('social.public.title')})}
  description={t('social.public.description')}
/>

<PageHeader
  title={t('social.public.title')}
  subtitle={t('social.public.description')}
/>

<form method="get" role="search" class="search">
  <label for="words">{t('social.public.search')}</label>
  <div class="field">
    <input
      id="words"
      name="q"
      type="search"
      maxlength="500"
      value={data.words}
    />
    <button>{t('social.public.find')}</button>
  </div>
</form>

{#if !data.words}
  <nav aria-label={t('social.public.games')} class="games">
    <!-- eslint-disable svelte/no-navigation-without-resolve -- pageOf resolves this page, with another query -->
    <a href={pageOf({})} aria-current={data.game ? undefined : 'page'}>
      {t('social.public.allGames')}
    </a>
    <!-- eslint-enable svelte/no-navigation-without-resolve -->
    {#each Object.entries(games) as [game, shown] (game)}
      <!-- eslint-disable svelte/no-navigation-without-resolve -- pageOf resolves this page, with another query -->
      <a
        href={pageOf({game})}
        aria-current={data.game === game ? 'page' : undefined}
      >
        {t(shown.name)}
      </a>
      <!-- eslint-enable svelte/no-navigation-without-resolve -->
    {/each}
  </nav>
{/if}

{#if data.problem}
  <Refusal problem={data.problem} />
{:else}
  {#if data.people.length}
    <Panel title={t('social.public.people')} id="people">
      <ul class="people" aria-labelledby="people">
        {#each data.people as found (found.user_id)}
          <li>
            <PersonLink
              id={found.user_id}
              me={data.account?.user_id}
              names={data.names}
            />
          </li>
        {/each}
      </ul>
    </Panel>
  {/if}
  <Panel
    title={data.words
      ? t('social.public.found', {words: data.words})
      : t('social.public.newest')}
    id="lists"
  >
    <ListRows
      lists={data.lists}
      labelledby="lists"
      me={data.account?.user_id}
      names={data.names}
      account={data.account}
      search={data.search}
      none={data.words ? t('social.public.noneFound') : t('social.public.none')}
    />
    {#if data.next}
      <p class="more">
        <!-- eslint-disable svelte/no-navigation-without-resolve -- pageOf resolves this page, with another query -->
        <a
          href={pageOf({
            q: data.words || undefined,
            game: data.words ? undefined : data.game,
            page: data.next,
          })}
        >
          {t('social.public.more')}
        </a>
        <!-- eslint-enable svelte/no-navigation-without-resolve -->
      </p>
    {/if}
  </Panel>
{/if}

<style>
  .search .field {
    display: flex;
    gap: var(--space-1);
    max-inline-size: var(--measure);
  }

  .search input {
    margin: 0;
  }

  .games {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-block: var(--space-2);
  }

  .games [aria-current='page'] {
    font-weight: 600;
    text-decoration: none;
  }

  .people {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    margin-block: var(--space-2) 0;
  }
</style>
