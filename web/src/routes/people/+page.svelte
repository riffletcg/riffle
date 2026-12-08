<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import Callout from '#lib/components/Callout.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Avatar, {avatarWords} from '#lib/components/social/Avatar.svelte';
  import PersonLink from '#lib/components/social/PersonLink.svelte';
  import {resolveStatic} from '#lib/paths.ts';
  import {avatars, type Follow} from '#lib/people.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const profile = $derived(data.profile);
</script>

<Head
  title={t('layout.title', {page: t('social.people.title')})}
  description={t('social.people.description')}
  indexed={false}
/>

<PageHeader
  title={t('social.people.title')}
  subtitle={t('social.people.description')}
/>

{#snippet people(
  title: string,
  id: string,
  shown: {people: Follow[]; next?: string},
  more: string,
  none: string,
)}
  <Panel {title} {id}>
    {#if shown.people.length}
      <ul class="people" aria-labelledby={id}>
        {#each shown.people as each (each.user_id)}
          <li>
            <PersonLink
              id={each.user_id}
              me={data.account?.user_id}
              names={data.names}
            />
          </li>
        {/each}
      </ul>
      {#if shown.next}
        <p class="more">
          <!-- eslint-disable svelte/no-navigation-without-resolve -- this page’s own address, with another query -->
          <a href={`?${new URLSearchParams({[more]: shown.next})}`}>
            {t('social.people.more')}
          </a>
          <!-- eslint-enable svelte/no-navigation-without-resolve -->
        </p>
      {/if}
    {:else}
      <p>{none}</p>
    {/if}
  </Panel>
{/snippet}

{#if !data.account}
  <SignedOut icon="account" title={t('social.people.signedOut')} />
{:else}
  <Panel title={t('social.people.profile')} id="profile">
    {#if profile}
      <p class="yours">
        <Avatar name={profile.avatar} size={32} />
        <a href={resolve('/people/[handle]', {handle: profile.handle})}>
          {t('social.people.open', {handle: profile.handle})}
        </a>
      </p>
      {#if profile.state === 'held'}
        <Callout tone="warning">{t('social.profile.held')}</Callout>
      {:else if profile.state === 'hidden'}
        <Callout tone="bad">{t('social.profile.hidden')}</Callout>
      {/if}
    {:else}
      <p>{t('social.people.none')}</p>
    {/if}
    {#if form?.problem}
      <Refusal problem={form.problem} />
    {/if}
    <p role="status">
      {#if form?.saved}
        {form.saved === 'shown'
          ? t('social.people.saved')
          : t('social.people.savedHeld')}
      {/if}
    </p>
    <form method="post" action="?/save" use:enhance>
      <label for="handle">{t('social.people.handle')}</label>
      <input
        id="handle"
        name="handle"
        required
        minlength="3"
        maxlength="30"
        autocomplete="username"
        aria-describedby="handle-help"
        value={profile?.handle ?? ''}
      />
      <p id="handle-help" class="small help">
        {t('social.people.handleHelp')}
      </p>
      <label for="display-name">{t('social.people.name')}</label>
      <input
        id="display-name"
        name="display_name"
        required
        maxlength="60"
        autocomplete="nickname"
        value={profile?.display_name ?? ''}
      />
      <label for="bio">{t('social.people.bio')}</label>
      <textarea id="bio" name="bio" maxlength="1000"
        >{profile?.bio ?? ''}</textarea
      >
      <fieldset>
        <legend>{t('social.people.avatar')}</legend>
        <div class="avatars">
          {#each avatars as avatar (avatar)}
            <label>
              <input
                type="radio"
                name="avatar"
                value={avatar}
                checked={(profile?.avatar ?? 'plain') === avatar}
              />
              <Avatar name={avatar} size={28} />
              {t(avatarWords[avatar])}
            </label>
          {/each}
        </div>
      </fieldset>
      <label>
        <input type="checkbox" name="public" checked={profile?.public} />
        {t('social.people.public')}
      </label>
      <p class="small help">{t('social.people.publicHelp')}</p>
      <label>
        <input
          type="checkbox"
          name="noindex"
          checked={profile?.search_indexing === false}
          aria-describedby="noindex-help"
        />
        {t('social.people.noindex')}
      </label>
      <p id="noindex-help" class="small help">
        {t('social.people.noindexHelp')}
      </p>
      <button>{t('social.people.save')}</button>
    </form>
  </Panel>

  <div class="columns">
    {@render people(
      t('social.people.following'),
      'following',
      data.following,
      'following',
      t('social.people.followingNone'),
    )}
    {@render people(
      t('social.people.followers'),
      'followers',
      data.followers,
      'followers',
      t('social.people.followersNone'),
    )}
  </div>

  <p>
    <!-- eslint-disable svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter -->
    <a href={resolveStatic('/lists/public')}>{t('social.people.find')}</a>
    <!-- eslint-enable svelte/no-navigation-without-resolve -->
  </p>
{/if}

<style>
  .yours {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .help {
    margin-block: calc(-1 * var(--space-1)) var(--space-2);
    color: var(--color-text-muted);
  }

  textarea {
    min-block-size: 6rem;
    font-family: var(--font-text);
  }

  .avatars {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(8rem, 1fr));
    gap: 0 var(--space-2);
  }

  .avatars label {
    gap: var(--space-1);
  }

  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(18rem, 1fr));
    gap: 0 var(--space-3);
  }

  .people {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .people li {
    padding-block: var(--space-0-5);
  }

  .more {
    margin-block: var(--space-2) 0;
  }
</style>
