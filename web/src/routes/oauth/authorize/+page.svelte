<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Head from '#lib/components/Head.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Refused from '#lib/components/account/Refused.svelte';
  import SignInCard from '#lib/components/account/SignInCard.svelte';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // A sign-in that begins here comes back here once it is finished.
  const signIn = $derived(
    `${resolve('/sign-in')}?${new URLSearchParams({return: data.here})}`,
  );
  const returnTo = $derived(
    form && 'returnTo' in form ? form.returnTo : undefined,
  );
  const refused = $derived(
    form && 'problem' in form ? form.problem : undefined,
  );

  // A browser that runs scripts goes back to the app by itself; the page's
  // own form may not send it there, since the site's forms answer only to it.
  $effect(() => {
    if (returnTo) {
      window.location.assign(returnTo);
    }
  });
</script>

<Head
  title={t('layout.title', {page: t('oauth.title')})}
  description={t('oauth.description')}
  indexed={false}
/>

{#if returnTo}
  <SignInCard title={t('oauth.title')}>
    <p role="status">{t('oauth.answered')}</p>
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the app's own address, which the service checked against the ones it registered -->
    <a class="button" href={returnTo}>{t('oauth.back')}</a>
  </SignInCard>
{:else if data.refused}
  <SignInCard title={t('oauth.title')}>
    <Refusal problem={data.refused} />
    <p>{t('oauth.refused')}</p>
  </SignInCard>
{:else if !data.asked}
  <SignInCard title={t('oauth.title')}>
    <p>{t('oauth.signedOut')}</p>
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the sign-in page, resolved above, with the way back here -->
    <a class="button" href={signIn}>{t('signIn.title')}</a>
  </SignInCard>
{:else}
  {@const asked = data.asked}
  <SignInCard title={t('oauth.heading', {app: asked.app ?? asked.client})}>
    <p>
      {t('oauth.explain', {
        resource: t('account.resource', {resource: asked.resource}),
      })}
    </p>
    {#if refused}
      <Refused problem={refused} passkeys={true} />
      {#if refused.code === 'request.reauthentication_required'}
        <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the sign-in page, resolved above, with the way back here -->
        <p><a href={signIn}>{t('oauth.signInAgain')}</a></p>
      {/if}
    {/if}
    <h2>{t('oauth.reaches')}</h2>
    <ul class="reaches">
      {#each asked.reaches as { area, reach } (area)}
        <li>{t('account.scope', {area: t('account.area', {area}), reach})}</li>
      {/each}
    </ul>
    {#if asked.readable.length}
      <Callout tone="warning">
        <p>{t('oauth.readable.heading')}</p>
        <ul>
          {#each asked.readable as set (set)}
            <li>{t('account.readable.set', {set})}</li>
          {/each}
        </ul>
        <p>{t('oauth.readable.explain')}</p>
      </Callout>
    {/if}
    <h2>{t('oauth.who')}</h2>
    {#if !asked.verified}
      <p><Badge tone="warning">{t('account.apps.unverified')}</Badge></p>
    {/if}
    <p>
      {t('oauth.app', {
        app: asked.app ?? asked.client,
        verified: String(asked.verified),
        returnsTo: asked.returnsTo,
      })}
    </p>
    {#if asked.uri}
      <p class="small">{t('oauth.uri', {uri: asked.uri})}</p>
    {/if}
    {#if asked.granted}
      <p class="small">{t('oauth.granted')}</p>
    {/if}
    <form method="post" class="answer">
      <button name="approved" value="true">{t('oauth.allow')}</button>
      <button name="approved" value="false" class="quiet">
        {t('oauth.deny')}
      </button>
    </form>
  </SignInCard>
{/if}

<style>
  .reaches {
    padding-inline-start: var(--space-3);
  }

  .answer {
    display: grid;
    gap: var(--space-1);
  }
</style>
