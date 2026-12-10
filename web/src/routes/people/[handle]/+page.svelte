<script lang="ts">
  import {enhance} from '$app/forms';
  import Callout from '#lib/components/Callout.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Avatar from '#lib/components/social/Avatar.svelte';
  import Comments from '#lib/components/social/Comments.svelte';
  import Liking from '#lib/components/social/Liking.svelte';
  import ListRows from '#lib/components/social/ListRows.svelte';
  import {resolveStatic} from '#lib/paths.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../report/moderated.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const me = $derived(data.account?.user_id);
</script>

{#if data.profile}
  {@const profile = data.profile}
  {@const own = profile.user_id === me}
  <Head
    title={t('layout.title', {page: profile.display_name})}
    description={t('social.profile.description', {
      name: profile.display_name,
      handle: profile.handle,
    })}
    indexed={data.indexed}
  />
  <div class="who">
    <Avatar name={profile.avatar} />
    <PageHeader
      title={profile.display_name}
      subtitle={t('social.profile.handle', {handle: profile.handle})}
    >
      {#snippet actions()}
        {#if own}
          <!-- eslint-disable svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter -->
          <a class="button quiet" href={resolveStatic('/people')}>
            {t('social.profile.edit')}
          </a>
          <!-- eslint-enable svelte/no-navigation-without-resolve -->
        {:else if me}
          <form
            method="post"
            action={data.followed ? '?/unfollow' : '?/follow'}
            use:enhance
          >
            <input type="hidden" name="user" value={profile.user_id} />
            <button class={data.followed ? 'quiet' : undefined}>
              {data.followed
                ? t('social.profile.unfollow')
                : t('social.profile.follow')}
            </button>
          </form>
        {/if}
      {/snippet}
    </PageHeader>
  </div>

  {#if own && profile.state === 'held'}
    <Callout tone="warning">{t('social.profile.held')}</Callout>
  {:else if own && profile.state === 'hidden'}
    <Callout tone="bad">{t('social.profile.hidden')}</Callout>
  {:else if own && !profile.public}
    <Callout tone="info">{t('social.profile.private')}</Callout>
  {/if}

  {#if form && 'problem' in form && form.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form && 'followed' in form}
      {t('social.profile.followed', {name: profile.display_name})}
    {:else if form && 'unfollowed' in form}
      {t('social.profile.unfollowed', {name: profile.display_name})}
    {:else if form && 'commented' in form && form.commented !== 'shown'}
      {t('social.comments.heldNow')}
    {/if}
  </p>

  {#if profile.bio}
    <p class="bio">{profile.bio}</p>
  {/if}

  <div class="actions">
    {#if data.likes}
      <Liking
        kind="social.profile"
        id={profile.user_id}
        likes={data.likes}
        signedIn={Boolean(me)}
        what={t('social.profile.what', {name: profile.display_name})}
      />
    {/if}
    {#if !own}
      <!-- eslint-disable svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
      <a
        href={reportHref(
          {kind: 'social.profile', id: profile.user_id},
          profile.user_id,
        )}
      >
        {t('social.report')}
      </a>
      <!-- eslint-enable svelte/no-navigation-without-resolve -->
    {/if}
  </div>

  <Panel title={t('social.profile.lists')} id="lists">
    {#if data.listsRefused}
      <Refusal problem={data.listsRefused} />
    {:else}
      <ListRows
        lists={data.lists}
        labelledby="lists"
        {me}
        names={data.names}
        account={data.account}
        search={data.search}
        none={t('social.profile.noLists')}
      />
    {/if}
  </Panel>

  <Comments
    kind="social.profile"
    id={profile.user_id}
    comments={data.comments}
    {me}
    names={data.names}
    refused={data.commentsRefused}
    more={data.moreComments
      ? `?${new URLSearchParams({comments: data.moreComments})}`
      : undefined}
  />
{:else}
  <Head
    title={t('layout.title', {page: t('social.profile.title')})}
    description={t('social.public.description')}
  />
  <PageHeader title={t('social.profile.title')} />
  {#if data.problem}
    <Refusal problem={data.problem} />
  {/if}
{/if}

<style>
  .who {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .who > :global(:last-child) {
    flex: 1;
  }

  .who form {
    margin: 0;
  }

  .bio {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-block-end: var(--space-3);
  }
</style>
