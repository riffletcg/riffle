<script lang="ts">
  import {enhance} from '$app/forms';
  import {refreshAll} from '$app/navigation';
  import {onMount} from 'svelte';
  import Badge from '#lib/components/Badge.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignInCard from '#lib/components/account/SignInCard.svelte';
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

{#if !data.account}
  <SignInCard title={t('account.title')}>
    {#if form?.problem}
      <Refusal problem={form.problem} />
    {/if}
    <p><Message id="account.signedOut" /></p>
  </SignInCard>
{:else}
  <div class="settings">
    <PageHeader
      title={t('account.title')}
      subtitle={t('account.email', {email: data.account.email})}
    >
      {#snippet actions()}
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
          <button class="quiet">{t('account.signOut')}</button>
        </form>
      {/snippet}
    </PageHeader>
    {#if form?.problem}
      <Refusal problem={form.problem} />
    {/if}

    <Panel title={t('account.passkeys.heading')} id="passkeys" flush>
      <p class="explain">{t('account.passkeys.explain')}</p>
      {#if data.account.passkeys.length}
        <ul class="rows">
          {#each data.account.passkeys as passkey (passkey.id)}
            <li>
              <p>
                <strong>{passkey.name}</strong>
                <span class="detail">
                  {t('account.passkeys.created', {created: passkey.created})}
                  {#if passkey.used}
                    {t('account.passkeys.used', {used: passkey.used})}
                  {/if}
                </span>
              </p>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="none">{t('account.passkeys.none')}</p>
      {/if}
      <div class="add">
        <p role="status">
          {#if added}{t('account.passkeys.added')}{/if}
        </p>
        {#if refused}
          <Refusal problem={refused} />
        {/if}
        {#if passkeys}
          <form onsubmit={add}>
            <label for="passkey-name">{t('account.passkeys.name')}</label>
            <div class="field">
              <input
                id="passkey-name"
                autocomplete="off"
                maxlength="100"
                required
                bind:value={name}
              />
              <button disabled={waiting}>{t('account.passkeys.add')}</button>
            </div>
          </form>
        {:else}
          <p class="small">{t('account.passkeys.unavailable')}</p>
        {/if}
      </div>
    </Panel>

    <Panel title={t('account.sessions.heading')} flush>
      <p class="explain">{t('account.sessions.explain')}</p>
      <ul class="rows sessions">
        {#each data.account.sessions as session (session.id)}
          <li>
            <p id="session-{session.id}">
              <strong>{session.browser}</strong>
              {#if session.current}
                <Badge tone="good">{t('account.sessions.current')}</Badge>
              {/if}
              <span class="detail">
                {t('account.sessions.signedIn', {
                  method: session.method,
                  created: session.created,
                  seen: session.seen,
                })}
                {#if session.network}
                  {t('account.sessions.network', {network: session.network})}
                {/if}
              </span>
            </p>
            {#if !session.current}
              <form method="post" action="?/endSession" use:enhance>
                <input type="hidden" name="session" value={session.id} />
                <button class="danger" aria-describedby="session-{session.id}">
                  {t('account.sessions.end')}
                </button>
              </form>
            {/if}
          </li>
        {/each}
      </ul>
    </Panel>

    <Panel title={t('account.overlays.heading')} flush>
      <p class="explain">{t('account.overlays.explain')}</p>
      {#if data.account.overlays.length}
        <ul class="rows overlays">
          {#each data.account.overlays as overlay (overlay.id)}
            <li>
              <p id="overlay-{overlay.id}">
                <strong>{overlay.channel}</strong>
                <span class="detail">
                  {t('account.overlays.about', {
                    kind: overlay.kind,
                    on: String(overlay.on),
                    created: overlay.created,
                  })}
                </span>
              </p>
              <div class="actions">
                <form method="post" action="?/switchOverlay" use:enhance>
                  <input type="hidden" name="overlay" value={overlay.id} />
                  <input type="hidden" name="on" value={String(!overlay.on)} />
                  <button class="quiet" aria-describedby="overlay-{overlay.id}">
                    {overlay.on
                      ? t('account.overlays.turnOff')
                      : t('account.overlays.turnOn')}
                  </button>
                </form>
                <form method="post" action="?/deleteOverlay" use:enhance>
                  <input type="hidden" name="overlay" value={overlay.id} />
                  <button
                    class="danger"
                    aria-describedby="overlay-{overlay.id}"
                  >
                    {t('account.overlays.delete')}
                  </button>
                </form>
              </div>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="none">{t('account.overlays.none')}</p>
      {/if}
    </Panel>

    <Panel title={t('account.sharing.heading')} flush>
      <p class="explain">{t('account.sharing.explain')}</p>
      <ul class="rows sharing">
        {#each data.account.sharing as shared (shared.kind)}
          <li>
            <p id="sharing-{shared.kind}">
              <span>{t(sharing[shared.kind])}</span>
              {#if shared.since}
                <Badge tone="good">
                  {t('account.sharing.since', {since: shared.since})}
                </Badge>
              {:else}
                <Badge>{t('account.sharing.off')}</Badge>
              {/if}
            </p>
            <form
              method="post"
              action={shared.since ? '?/stopSharing' : '?/share'}
              use:enhance
            >
              <input type="hidden" name="kind" value={shared.kind} />
              <button
                class:quiet={Boolean(shared.since)}
                aria-describedby="sharing-{shared.kind}"
              >
                {shared.since
                  ? t('account.sharing.stop')
                  : t('account.sharing.start')}
              </button>
            </form>
          </li>
        {/each}
      </ul>
    </Panel>
  </div>
{/if}

<style>
  .settings {
    max-inline-size: 60rem;
    margin-inline: auto;
  }

  .explain,
  .none {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .explain {
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .rows {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Each row is a thing on the left and what can be done with it on the right. */
  .rows li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1-5) var(--space-3);
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .rows li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .rows p {
    flex: 1 1 20rem;
    min-inline-size: 0;
    margin: 0;
  }

  .rows strong {
    margin-inline-end: var(--space-1);
    /* A browser's name for itself has no spaces to break at. */
    overflow-wrap: anywhere;
  }

  .detail {
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-small);
    line-height: var(--leading-dense);
  }

  .sharing p {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: var(--space-1);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .add {
    padding: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
    border-radius: 0 0 var(--radius) var(--radius);
    background: var(--color-shade);
  }

  .add p {
    margin: 0;
  }

  .field {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .field input {
    flex: 1 1 16rem;
    max-inline-size: none;
    margin: 0;
  }

  .actions .danger {
    margin-inline-start: var(--space-1);
  }
</style>
