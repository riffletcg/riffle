<!-- A page of one list someone shared: the list, or why it cannot be shown. -->
<script lang="ts">
  import {resolveStatic} from '#lib/paths.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import type {Names} from '#lib/people.ts';
  import type {Problem} from '#lib/problems.ts';
  import type {Account} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import EmptyState from '../EmptyState.svelte';
  import Head from '../Head.svelte';
  import PageHeader from '../PageHeader.svelte';
  import Refusal from '../Refusal.svelte';
  import type {Shared} from './lists.ts';
  import ListView from './ListView.svelte';

  interface Props {
    data: {
      list?: Shared;
      /** Whether search engines may list the page. */
      indexed: boolean;
      problem?: Problem;
      names: Names;
      account?: Account;
      search?: string;
      market?: string;
      vendors: Record<string, {name: string; market: string}>;
    };
    /** What the page says when the service has no list to show here. */
    gone: MessageKey;
  }

  const {data, gone}: Props = $props();
</script>

<Head
  title={t('layout.title', {
    page: data.list?.name ?? t('social.list.title'),
  })}
  description={t('social.list.description')}
  indexed={data.indexed}
/>

{#if data.list}
  <PageHeader title={data.list.name} />
  <ListView
    list={data.list}
    me={data.account?.user_id}
    names={data.names}
    account={data.account}
    search={data.search}
    market={data.market}
    vendors={data.vendors}
  />
{:else}
  <PageHeader title={t('social.list.title')} />
  {#if data.problem}
    <Refusal problem={data.problem} />
  {:else}
    <EmptyState title={t(gone)} icon="lists">
      <p>{t('social.list.goneWhy')}</p>
      {#snippet actions()}
        <!-- eslint-disable svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter -->
        <a class="button quiet" href={resolveStatic('/lists/public')}>
          {t('social.public.title')}
        </a>
        <!-- eslint-enable svelte/no-navigation-without-resolve -->
      {/snippet}
    </EmptyState>
  {/if}
{/if}
