<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon, {type IconName} from '#lib/components/Icon.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignInCard from '#lib/components/account/SignInCard.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {passkeysWork, signInWithPasskey} from '#lib/passkeys.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // What an account keeps, each with the drawing of its area of the site.
  const keeps: Array<{icon: IconName; words: MessageKey}> = [
    {icon: 'lists', words: 'signIn.keeps.lists'},
    {icon: 'collection', words: 'signIn.keeps.collection'},
    {icon: 'events', words: 'signIn.keeps.events'},
    {icon: 'trades', words: 'signIn.keeps.trades'},
  ];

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
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of the site's own, which the server checked
      await goto(data.back ?? resolve('/account'));
    }
  }
</script>

<Head
  title={t('layout.title', {page: t('signIn.title')})}
  description={t('signIn.description')}
/>

{#if form?.sent}
  <SignInCard title={t('signIn.sent.title')}>
    <p>{t('signIn.sent.body', {email: form.email})}</p>
    <p class="small">{t('signIn.sent.same')}</p>
  </SignInCard>
{:else}
  <SignInCard title={t('signIn.title')}>
    <p>{t('signIn.intro')}</p>

    <h2 id="by-email">{t('signIn.link.heading')}</h2>
    <p>{t('signIn.link.explain')}</p>
    {#if form?.problem}
      <Refusal id="email-problem" problem={form.problem} />
    {/if}
    <form method="post" aria-labelledby="by-email">
      {#if data.back}
        <input type="hidden" name="return" value={data.back} />
      {/if}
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

    <div class="or"><span>{t('signIn.or')}</span></div>

    <h2>{t('signIn.passkey.heading')}</h2>
    <p>{t('signIn.passkey.explain')}</p>
    {#if refused}
      <Refusal problem={refused} />
    {/if}
    {#if passkeys}
      <button
        type="button"
        class="quiet"
        disabled={waiting}
        onclick={usePasskey}
      >
        {t('signIn.passkey.button')}
      </button>
    {:else}
      <p class="small">{t('signIn.passkey.unavailable')}</p>
    {/if}
  </SignInCard>

  <aside class="keeps" aria-labelledby="keeps">
    <p id="keeps">{t('signIn.keeps.heading')}</p>
    <ul>
      {#each keeps as kept (kept.words)}
        <li>
          <span class="mark"><Icon name={kept.icon} /></span>
          {t(kept.words)}
        </li>
      {/each}
    </ul>
  </aside>
{/if}

<style>
  .or {
    display: flex;
    align-items: center;
    gap: var(--space-1-5);
    margin-block: var(--space-3);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  .or::before,
  .or::after {
    flex: 1;
    border-block-start: 0.0625rem solid var(--color-line);
    content: '';
  }

  button.quiet {
    inline-size: 100%;
  }

  .keeps {
    max-inline-size: 28rem;
    margin: var(--space-4) auto 0;
  }

  .keeps p {
    margin-block-end: var(--space-1-5);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-align: center;
    text-transform: uppercase;
  }

  .keeps ul {
    display: grid;
    gap: var(--space-1-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .keeps li {
    display: flex;
    align-items: center;
    gap: var(--space-1-5);
    margin: 0;
    font-size: var(--size-small);
    line-height: var(--leading-dense);
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 2.25rem;
    block-size: 2.25rem;
    border-radius: var(--radius-small);
    background: var(--color-tint);
    color: var(--color-link);
  }
</style>
