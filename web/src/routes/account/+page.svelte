<script lang="ts">
  import {enhance} from '$app/forms';
  import {refreshAll} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Badge from '#lib/components/Badge.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Apps from '#lib/components/account/Apps.svelte';
  import Handles from '#lib/components/account/Handles.svelte';
  import Logs from '#lib/components/account/Logs.svelte';
  import Refused from '#lib/components/account/Refused.svelte';
  import Section from '#lib/components/account/Section.svelte';
  import SignInCard from '#lib/components/account/SignInCard.svelte';
  import Tokens from '#lib/components/account/Tokens.svelte';
  import Unlocking from '#lib/components/account/Unlocking.svelte';
  import YourData from '#lib/components/account/YourData.svelte';
  import {addPasskey, passkeysWork} from '#lib/passkeys.ts';
  import {forgetDevice} from '#lib/saved.ts';
  import type {Problem} from '#lib/problems.ts';
  import {sharing} from '#lib/sharing.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // A refusal is shown in the part of the page whose form was refused.
  const refusedIn = (part: string) =>
    form && 'at' in form && form.at === part ? form.problem : undefined;
  const hasPasskeys = $derived(Boolean(data.account?.passkeys.length));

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
  indexed={false}
/>

<!-- Once the session has ended, this browser's copy of the person's rows goes too. -->
{#snippet signOut()}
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

{#if data.closed}
  {@const closed = data.closed}
  <div class="settings">
    <PageHeader
      title={t('account.title')}
      subtitle={t('account.email', {email: closed.email})}
    >
      {#snippet actions()}
        {@render signOut()}
      {/snippet}
    </PageHeader>
    {#if refusedIn('account')}
      <Refusal problem={refusedIn('account')!} />
    {/if}
    <Callout tone="bad" icon="alert">
      <h2>{t('account.closed.heading', {at: closed.at})}</h2>
      <blockquote><bdi>{closed.reason}</bdi></blockquote>
      <p>{t('account.closed.until', {until: closed.until})}</p>
      <p><Message id="account.closed.policy" /></p>
    </Callout>
    <YourData
      email={closed.email}
      problem={refusedIn('data')}
      passkeys={false}
      closed
    />
  </div>
{:else if !data.account}
  <SignInCard title={t('account.title')}>
    {#if form && 'erased' in form}
      <p role="status">{t('account.erase.done')}</p>
    {:else}
      {#if refusedIn('account')}
        <Refusal problem={refusedIn('account')!} />
      {/if}
      <p><Message id="account.signedOut" /></p>
    {/if}
  </SignInCard>
{:else}
  {@const account = data.account}
  <div class="settings">
    <PageHeader
      title={t('account.title')}
      subtitle={t('account.email', {email: account.email})}
    >
      {#snippet actions()}
        <a
          class="button quiet"
          href={account.handle
            ? resolve('/people/[handle]', {handle: account.handle})
            : resolve('/people')}
        >
          {account.handle ? t('account.profile') : t('account.makeProfile')}
        </a>
        {@render signOut()}
      {/snippet}
    </PageHeader>
    {#if refusedIn('account')}
      <Refusal problem={refusedIn('account')!} />
    {/if}

    <Section
      title={t('account.passkeys.heading')}
      id="passkeys"
      explain={t('account.passkeys.explain')}
    >
      {#if refusedIn('passkeys')}
        <Refused problem={refusedIn('passkeys')!} passkeys={hasPasskeys} />
      {/if}
      {#if account.passkeys.length}
        <ul class="rows">
          {#each account.passkeys as passkey (passkey.id)}
            <li>
              <p id="passkey-{passkey.id}">
                <strong>{passkey.name}</strong>
                <span class="detail">
                  {t('account.passkeys.created', {created: passkey.created})}
                  {#if passkey.used}
                    {t('account.passkeys.used', {used: passkey.used})}
                  {/if}
                </span>
              </p>
              <form method="post" action="?/removePasskey" use:enhance>
                <input type="hidden" name="passkey" value={passkey.id} />
                <button class="danger" aria-describedby="passkey-{passkey.id}">
                  {t('account.passkeys.remove')}
                </button>
              </form>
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
          <Refused problem={refused} passkeys={hasPasskeys} />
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
    </Section>

    <Unlocking
      user={account.user}
      passkeys={account.passkeys}
      approvals={account.approvals}
      problem={refusedIn('unlocking')}
    />

    <Section
      title={t('account.sessions.heading')}
      id="sessions"
      explain={t('account.sessions.explain')}
    >
      {#if refusedIn('sessions')}
        <Refusal problem={refusedIn('sessions')!} />
      {/if}
      <ul class="rows sessions">
        {#each account.sessions as session (session.id)}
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
    </Section>

    <Tokens
      tokens={account.tokens}
      made={form && 'made' in form ? form.made : undefined}
      problem={refusedIn('tokens')}
      passkeys={hasPasskeys}
    />

    <Apps
      apps={account.apps}
      readable={account.readable}
      switches={account.switches}
      provider={account.provider}
      problem={refusedIn('apps')}
      passkeys={hasPasskeys}
    />

    <Handles
      claims={account.claims}
      sources={account.sources}
      verified={Boolean(form && 'handleVerified' in form)}
      problem={refusedIn('handles')}
    />

    <Section
      title={t('account.overlays.heading')}
      id="overlays"
      explain={t('account.overlays.explain')}
    >
      {#if refusedIn('overlays')}
        <Refusal problem={refusedIn('overlays')!} />
      {/if}
      {#if account.overlays.length}
        <ul class="rows overlays">
          {#each account.overlays as overlay (overlay.id)}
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
    </Section>

    <Section
      title={t('account.sharing.heading')}
      id="sharing"
      explain={t('account.sharing.explain')}
    >
      {#if refusedIn('sharing')}
        <Refusal problem={refusedIn('sharing')!} />
      {/if}
      <ul class="rows sharing">
        {#each account.sharing as shared (shared.kind)}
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
    </Section>

    <YourData
      email={account.email}
      emailSent={form && 'emailSent' in form ? form.emailSent : undefined}
      problem={refusedIn('data') ?? account.exportRefused}
      passkeys={hasPasskeys}
    />

    <Logs access={account.access} events={account.events} />
  </div>
{/if}

<style>
  .settings {
    max-inline-size: 60rem;
    margin-inline: auto;
  }

  .sharing p {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: var(--space-1);
  }

  .add p {
    margin: 0;
  }

  h2 {
    margin-block: 0 var(--space-1);
    font-size: var(--size-text);
  }

  blockquote {
    margin: 0 0 var(--space-1);
    padding-inline-start: var(--space-1-5);
    border-inline-start: 0.1875rem solid currentcolor;
    white-space: pre-wrap;
  }
</style>
