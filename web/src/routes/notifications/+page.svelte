<script lang="ts">
  import {enhance, type SubmitFunction} from '$app/forms';
  import {invalidateAll} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Badge from '#lib/components/Badge.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import {
    kindName,
    noticeKinds,
    noticePage,
    noticeText,
    type Subscription,
  } from './notices.ts';
  import {canPush, pushedTo, subscribe, unsubscribe} from './push.ts';
  import {countUnread, onNotice} from './unread.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const unreadIds = $derived(
    data.me
      ? data.notices
          .filter(notice => !notice.read_at)
          .map(notice => notice.delivery_id)
      : [],
  );

  const channels: Record<Subscription['channel'], MessageKey> = {
    email: 'notifications.channel.email',
    push: 'notifications.channel.push',
    webhook: 'notifications.channel.webhook',
  };

  // Push needs the page's script, so it is offered once the script finds the browser can have it.
  let pushable = $state(false);
  // Where this browser's push subscription sends, to tell its channel apart.
  let here = $state<string>();
  // Why this browser could not be subscribed, said by the page itself.
  let pushProblem = $state<Problem>();
  let denied = $state(false);

  onMount(() => {
    pushable = canPush();
    if (pushable) {
      void pushedTo().then(endpoint => (here = endpoint));
    }
    return onNotice(() => void invalidateAll());
  });

  /** The address a push channel sends to, read from the subscription the service keeps. */
  function pushAddress(subscription: Subscription): string | undefined {
    try {
      return JSON.parse(subscription.endpoint ?? '').endpoint;
    } catch {
      return undefined;
    }
  }

  /** Updates the count beside the header once a form has changed what is read. */
  const recount: SubmitFunction =
    () =>
    async ({update}) => {
      await update();
      await countUnread();
    };

  /** Subscribes this browser before the form is sent, when the channel is push. */
  const addChannel: SubmitFunction = async ({formData, cancel}) => {
    pushProblem = undefined;
    denied = false;
    if (formData.get('channel') === 'push') {
      const asked = await subscribe();
      if ('subscription' in asked) {
        formData.set('endpoint', asked.subscription);
        here = await pushedTo();
      } else {
        denied = 'denied' in asked;
        pushProblem = 'problem' in asked ? asked.problem : undefined;
        cancel();
      }
    }
  };

  /** Ends this browser's own push subscription too, when its channel is stopped. */
  const stopChannel =
    (address: string | undefined): SubmitFunction =>
    async () => {
      if (address && address === here) {
        await unsubscribe(address);
        here = undefined;
      }
    };
</script>

<Head
  title={t('layout.title', {page: t('notifications.title')})}
  description={t('notifications.description')}
  indexed={false}
/>

<PageHeader
  title={t('notifications.title')}
  subtitle={t('notifications.description')}
>
  {#snippet actions()}
    {#if data.me && unreadIds.length}
      <form method="post" action="?/readAll" use:enhance={recount}>
        {#each unreadIds as id (id)}
          <input type="hidden" name="notice" value={id} />
        {/each}
        <button class="quiet">{t('notifications.readAll')}</button>
      </form>
    {/if}
  {/snippet}
</PageHeader>

{#if !data.me}
  <SignedOut icon="info" title={t('notifications.signedOut')} />
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {:else if pushProblem}
    <Refusal problem={pushProblem} />
  {/if}
  <p role="status" class="told">
    {#if form?.subscribed}
      <Status tone="good">
        {t('notifications.subscribed', {channel: form.subscribed})}
      </Status>
    {:else if form?.unsubscribed}
      <Status tone="good">{t('notifications.unsubscribed')}</Status>
    {:else if denied}
      <Status tone="warning">{t('notifications.denied')}</Status>
    {/if}
  </p>

  <div class="columns">
    <Panel title={t('notifications.list')} id="notices" flush>
      {#if data.notices.length}
        <ul aria-labelledby="notices" class="rows">
          {#each data.notices as notice (notice.delivery_id)}
            {@const page = noticePage(notice)}
            <li class:unread={!notice.read_at}>
              <div class="top">
                <p class="text"><bdi>{noticeText(notice)}</bdi></p>
                {#if !notice.read_at}
                  <Badge tone="brand">{t('notifications.new')}</Badge>
                {/if}
              </div>
              <div class="actions">
                <span class="small">
                  {t('notifications.at', {at: new Date(notice.created_at)})}
                </span>
                {#if page}
                  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where each kind of notice names its page -->
                  <a href={page}>{t('notifications.open')}</a>
                {/if}
                {#if !notice.read_at}
                  <form method="post" action="?/read" use:enhance={recount}>
                    <input
                      type="hidden"
                      name="notice"
                      value={notice.delivery_id}
                    />
                    <button class="quiet">
                      {t('notifications.read')}
                    </button>
                  </form>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
        {#if data.next}
          <p class="more">
            <a
              href={resolve(
                `/notifications?${new URLSearchParams({page: data.next})}`,
              )}
            >
              {t('notifications.more')}
            </a>
          </p>
        {/if}
      {:else}
        <div class="inside">
          <EmptyState title={t('notifications.none')} icon="info">
            <p>{t('notifications.noneExplain')}</p>
          </EmptyState>
        </div>
      {/if}
    </Panel>

    <Panel title={t('notifications.channels')} id="channels">
      <p class="small">{t('notifications.channelsExplain')}</p>
      {#if form?.secret}
        <Callout tone="warning" icon="warning">
          <p>{t('notifications.secret')}</p>
          <p><code>{form.secret}</code></p>
        </Callout>
      {/if}
      {#if data.subscriptions.length}
        <ul aria-labelledby="channels" class="channels">
          {#each data.subscriptions as subscription (subscription.subscription_id)}
            {@const address =
              subscription.channel === 'push'
                ? pushAddress(subscription)
                : undefined}
            <li>
              <span>
                {t('notifications.channelOf', {
                  kind: kindName(subscription.kind),
                  channel: t(channels[subscription.channel]),
                })}
                {#if subscription.channel === 'webhook'}
                  <bdi class="small">{subscription.endpoint}</bdi>
                {:else if address && address === here}
                  <Badge tone="info">{t('notifications.thisBrowser')}</Badge>
                {/if}
              </span>
              <form
                method="post"
                action="?/unsubscribe"
                use:enhance={stopChannel(address)}
              >
                <input
                  type="hidden"
                  name="subscription"
                  value={subscription.subscription_id}
                />
                <button class="quiet">{t('notifications.stop')}</button>
              </form>
            </li>
          {/each}
        </ul>
      {/if}

      <form method="post" action="?/subscribe" use:enhance={addChannel}>
        <Fields>
          <div class="wide">
            <label for="kind">{t('notifications.which')}</label>
            <select id="kind" name="kind">
              <option value="*">{kindName('*')}</option>
              {#each Object.keys(noticeKinds) as kind (kind)}
                <option value={kind}>{kindName(kind)}</option>
              {/each}
            </select>
          </div>
          <fieldset class="wide">
            <legend>{t('notifications.how')}</legend>
            {#each Object.entries(channels) as [each, words] (each)}
              {#if each !== 'push' || pushable}
                <label>
                  <input
                    type="radio"
                    name="channel"
                    value={each}
                    checked={each === 'email'}
                  />
                  {t(words)}
                </label>
              {/if}
            {/each}
          </fieldset>
          <div class="wide">
            <label for="endpoint">{t('notifications.webhook')}</label>
            <input
              id="endpoint"
              name="endpoint"
              type="url"
              pattern="https://.*"
              maxlength="1024"
              aria-describedby="webhook-help"
            />
            <p id="webhook-help" class="small">
              {t('notifications.webhookHelp')}
            </p>
          </div>
        </Fields>
        <button>{t('notifications.add')}</button>
      </form>
    </Panel>
  </div>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 26rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .rows,
  .channels {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows > li {
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .rows > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  /* An unread notice is marked by a bar at its start as well as by its badge. */
  .rows > li.unread {
    padding-inline-start: calc(var(--space-2) - 0.1875rem);
    border-inline-start: 0.1875rem solid var(--color-brand);
  }

  .top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .text {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-0-5) var(--space-2);
  }

  form {
    margin: 0;
  }

  .channels {
    margin-block-end: var(--space-2);
  }

  .channels li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1);
    margin: 0;
    padding-block: var(--space-1);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .more,
  .inside {
    margin: 0;
    padding: var(--space-2);
  }
</style>
