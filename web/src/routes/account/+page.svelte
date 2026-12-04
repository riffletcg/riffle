<script lang="ts">
  import {enhance} from '$app/forms';
  import {refreshAll} from '$app/navigation';
  import {onMount} from 'svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import {addPasskey, passkeysWork} from '#lib/passkeys.ts';
  import {forgetDevice} from '#lib/saved.ts';
  import type {Problem} from '#lib/problems.ts';
  import {sharing} from '#lib/sharing.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // The form for a new passkey appears once a script has found that it would work.
  let passkeys = $state(false);
  let waiting = $state(false);
  let added = $state(false);
  let refused = $state<Problem>();
  let name = $state('');

  onMount(() => {
    passkeys = passkeysWork();
  });

  async function add(event: {preventDefault(): void}) {
    event.preventDefault();
    waiting = true;
    added = false;
    refused = await addPasskey(name);
    waiting = false;
    if (!refused) {
      name = '';
      added = true;
      await refreshAll();
    }
  }
</script>

<Head
  title={t('layout.title', {page: t('account.title')})}
  description={t('account.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

<h1>{t('account.title')}</h1>
{#if form?.problem}
  <Refusal problem={form.problem} />
{/if}
{#if !data.account}
  <p><Message id="account.signedOut" /></p>
{:else}
  <p>{t('account.email', {email: data.account.email})}</p>
  <!-- Once the session has ended, this browser's copy of the person's rows goes too. -->
  <form
    method="post"
    action="?/signOut"
    use:enhance={() =>
      async ({result, update}) => {
        if (result.type !== 'failure') {
          await forgetDevice();
        }
        await update();
      }}
  >
    <button>{t('account.signOut')}</button>
  </form>

  <h2 id="passkeys">{t('account.passkeys.heading')}</h2>
  <p>{t('account.passkeys.explain')}</p>
  {#if data.account.passkeys.length}
    <ul>
      {#each data.account.passkeys as passkey (passkey.id)}
        <li>
          <strong>{passkey.name}</strong>
          <span>
            {t('account.passkeys.created', {created: passkey.created})}
          </span>
          {#if passkey.used}
            <span>{t('account.passkeys.used', {used: passkey.used})}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t('account.passkeys.none')}</p>
  {/if}
  <p role="status">
    {#if added}{t('account.passkeys.added')}{/if}
  </p>
  {#if refused}
    <Refusal problem={refused} />
  {/if}
  {#if passkeys}
    <form onsubmit={add}>
      <label for="passkey-name">{t('account.passkeys.name')}</label>
      <input
        id="passkey-name"
        autocomplete="off"
        maxlength="100"
        required
        bind:value={name}
      />
      <button disabled={waiting}>{t('account.passkeys.add')}</button>
    </form>
  {:else}
    <p>{t('account.passkeys.unavailable')}</p>
  {/if}

  <h2>{t('account.sessions.heading')}</h2>
  <p>{t('account.sessions.explain')}</p>
  <ul class="sessions">
    {#each data.account.sessions as session (session.id)}
      <li>
        <p id="session-{session.id}">
          <strong>{session.browser}</strong>
          <span>
            {t('account.sessions.signedIn', {
              method: session.method,
              created: session.created,
              seen: session.seen,
            })}
          </span>
          {#if session.network}
            <span>
              {t('account.sessions.network', {network: session.network})}
            </span>
          {/if}
          {#if session.current}
            <span>{t('account.sessions.current')}</span>
          {/if}
        </p>
        {#if !session.current}
          <form method="post" action="?/endSession" use:enhance>
            <input type="hidden" name="session" value={session.id} />
            <button aria-describedby="session-{session.id}">
              {t('account.sessions.end')}
            </button>
          </form>
        {/if}
      </li>
    {/each}
  </ul>

  <h2>{t('account.overlays.heading')}</h2>
  <p>{t('account.overlays.explain')}</p>
  {#if data.account.overlays.length}
    <ul class="overlays">
      {#each data.account.overlays as overlay (overlay.id)}
        <li>
          <p id="overlay-{overlay.id}">
            <strong>{overlay.channel}</strong>
            <span>
              {t('account.overlays.about', {
                kind: overlay.kind,
                on: String(overlay.on),
                created: overlay.created,
              })}
            </span>
          </p>
          <form method="post" action="?/switchOverlay" use:enhance>
            <input type="hidden" name="overlay" value={overlay.id} />
            <input type="hidden" name="on" value={String(!overlay.on)} />
            <button aria-describedby="overlay-{overlay.id}">
              {overlay.on
                ? t('account.overlays.turnOff')
                : t('account.overlays.turnOn')}
            </button>
          </form>
          <form method="post" action="?/deleteOverlay" use:enhance>
            <input type="hidden" name="overlay" value={overlay.id} />
            <button aria-describedby="overlay-{overlay.id}">
              {t('account.overlays.delete')}
            </button>
          </form>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t('account.overlays.none')}</p>
  {/if}

  <h2>{t('account.sharing.heading')}</h2>
  <p>{t('account.sharing.explain')}</p>
  <ul class="sharing">
    {#each data.account.sharing as shared (shared.kind)}
      <li>
        <p id="sharing-{shared.kind}">
          <strong>{t(sharing[shared.kind])}</strong>
          <span>
            {shared.since
              ? t('account.sharing.since', {since: shared.since})
              : t('account.sharing.off')}
          </span>
        </p>
        <form
          method="post"
          action={shared.since ? '?/stopSharing' : '?/share'}
          use:enhance
        >
          <input type="hidden" name="kind" value={shared.kind} />
          <button aria-describedby="sharing-{shared.kind}">
            {shared.since
              ? t('account.sharing.stop')
              : t('account.sharing.start')}
          </button>
        </form>
      </li>
    {/each}
  </ul>
{/if}

<style>
  form {
    margin-block-end: var(--space-2);
  }

  li {
    margin-block-end: var(--space-1);
  }

  strong,
  span {
    display: block;
  }

  /* A browser's name for itself has no spaces to break at. */
  .sessions strong {
    overflow-wrap: anywhere;
  }
</style>
