<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Head from '#lib/components/Head.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {passkeysWork, signInWithPasskey} from '#lib/passkeys.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {form}: PageProps = $props();

  // The passkey button appears once a script has found that it would work.
  let passkeys = $state(false);
  let waiting = $state(false);
  let refused = $state<Problem>();

  onMount(() => {
    passkeys = passkeysWork();
  });

  async function usePasskey() {
    waiting = true;
    refused = await signInWithPasskey();
    waiting = false;
    if (!refused) {
      await goto(resolve('/account'));
    }
  }
</script>

<Head
  title={t('layout.title', {page: t('signIn.title')})}
  description={t('signIn.description')}
/>

{#if form?.sent}
  <h1>{t('signIn.sent.title')}</h1>
  <p>{t('signIn.sent.body', {email: form.email})}</p>
  <p>{t('signIn.sent.same')}</p>
{:else}
  <h1>{t('signIn.title')}</h1>
  <p>{t('signIn.intro')}</p>

  <h2 id="by-email">{t('signIn.link.heading')}</h2>
  <p>{t('signIn.link.explain')}</p>
  {#if form?.problem}
    <Refusal id="email-problem" problem={form.problem} />
  {/if}
  <form method="post" aria-labelledby="by-email">
    <label for="email">{t('signIn.link.email')}</label>
    <input
      id="email"
      name="email"
      type="email"
      autocomplete="email"
      required
      value={form?.email}
      aria-invalid={form?.problem ? 'true' : undefined}
      aria-describedby={form?.problem ? 'email-problem' : undefined}
    />
    <button>{t('signIn.link.send')}</button>
  </form>

  <h2>{t('signIn.passkey.heading')}</h2>
  <p>{t('signIn.passkey.explain')}</p>
  {#if refused}
    <Refusal problem={refused} />
  {/if}
  {#if passkeys}
    <button type="button" disabled={waiting} onclick={usePasskey}>
      {t('signIn.passkey.button')}
    </button>
  {:else}
    <p>{t('signIn.passkey.unavailable')}</p>
  {/if}
{/if}
