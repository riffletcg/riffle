<!--
  The account's two logs, newest first: every time a token, an app, or a
  member of staff reached its data, and what happened to how it signs in.
  Each shows a page at a time, with a link to the older entries.
-->
<script lang="ts">
  import {page} from '$app/state';
  import type {Snippet} from 'svelte';
  import {t} from '#lib/words.ts';
  import Section from './Section.svelte';

  interface Log<T> {
    entries: Array<T & {id: number; at: Date}>;
    /** The token of the page of older entries, when there are more. */
    older?: string;
  }

  interface Props {
    access: Log<{actor: string; token?: string; action: string}>;
    events: Log<{kind: string; method: string; network?: string}>;
  }

  const {access, events}: Props = $props();

  /** The address of this page with a log's older entries, the other log as it is. */
  function olderOf(name: 'access' | 'events', token: string) {
    const query = new URLSearchParams(page.url.search);
    query.set(name, token);
    query.delete('refused');
    return `?${query}#${name}`;
  }
</script>

<!-- One log's page of entries: each row is drawn by the log's own snippet, from its place in the page. -->
{#snippet log(
  name: 'access' | 'events',
  shown: Log<object>,
  row: Snippet<[number]>,
)}
  {#if shown.entries.length}
    <ul class="rows">
      {#each shown.entries as entry, index (entry.id)}
        <li>
          <p>
            {@render row(index)}
            <span class="detail">
              {t('account.logs.at', {at: entry.at})}
            </span>
          </p>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">{t('account.logs.none')}</p>
  {/if}
  {#if shown.older}
    <p class="none">
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- this page's own address, with another query -->
      <a href={olderOf(name, shown.older)}>{t('account.logs.older')}</a>
    </p>
  {/if}
{/snippet}

{#snippet reached(index: number)}
  {@const entry = access.entries[index]}
  {t('account.access.actor', {actor: entry.actor, token: entry.token ?? ''})}
  <code class="detail">{entry.action}</code>
{/snippet}

{#snippet happened(index: number)}
  {@const entry = events.entries[index]}
  {t('account.events.kind', {kind: entry.kind, method: entry.method})}
  {#if entry.network}
    <span class="detail">
      {t('account.sessions.network', {network: entry.network})}
    </span>
  {/if}
{/snippet}

<Section
  title={t('account.events.heading')}
  id="events"
  explain={t('account.events.explain')}
>
  {@render log('events', events, happened)}
</Section>

<Section
  title={t('account.access.heading')}
  id="access"
  explain={t('account.access.explain')}
>
  {@render log('access', access, reached)}
</Section>
