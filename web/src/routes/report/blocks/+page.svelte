<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {person} from '#lib/people.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('blocks.title')})}
  description={t('blocks.description')}
  indexed={false}
/>

<PageHeader title={t('blocks.title')} subtitle={t('blocks.description')} />

{#if !data.me}
  <SignedOut icon="account" title={t('blocks.signedOut')} />
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.unblocked}
      <Status tone="good">{t('blocks.unblocked')}</Status>
    {/if}
  </p>
  <Panel title={t('blocks.list')} id="blocked" flush>
    {#if data.blocked.length}
      <ul aria-labelledby="blocked" class="rows">
        {#each data.blocked as user (user)}
          <li>
            <bdi>{person(user, data.me, data.names)}</bdi>
            <form method="post" action="?/unblock" use:enhance>
              <input type="hidden" name="user" value={user} />
              <button class="quiet">
                {t('blocks.unblock')}
                <span class="visually-hidden">
                  {person(user, data.me, data.names)}
                </span>
              </button>
            </form>
          </li>
        {/each}
      </ul>
      {#if data.next}
        <p class="more">
          <a
            href={resolve(
              `/report/blocks?${new URLSearchParams({page: data.next})}`,
            )}
          >
            {t('blocks.more')}
          </a>
        </p>
      {/if}
    {:else}
      <div class="inside">
        <EmptyState title={t('blocks.none')} icon="account">
          <p>{t('blocks.explain')}</p>
        </EmptyState>
      </div>
    {/if}
  </Panel>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .rows {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding: var(--space-1) var(--space-2);
  }

  .rows li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .rows form {
    margin: 0;
  }

  .more,
  .inside {
    margin: 0;
    padding: var(--space-2);
  }
</style>
