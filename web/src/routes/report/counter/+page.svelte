<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import Facts from '#lib/components/Facts.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {t} from '#lib/words.ts';
  import {noticeFacts} from '../facts.ts';
  import {answerable, noticeStates} from '../moderated.ts';
  import Sender from '../Sender.svelte';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('counterNotice.title')})}
  description={t('counterNotice.description')}
  indexed={false}
/>

<PageHeader
  title={t('counterNotice.title')}
  subtitle={t('counterNotice.description')}
>
  {#snippet actions()}
    <a class="button quiet" href={resolve('/report/policy')}>
      {t('policy.title')}
    </a>
  {/snippet}
</PageHeader>

{#if !data.me}
  <SignedOut icon="alert" title={t('counterNotice.signedOut')} />
{:else}
  {#if form?.problem ?? data.problem}
    <Refusal problem={(form?.problem ?? data.problem)!} />
  {/if}
  <p role="status" class="told">
    {#if form?.answered}
      <Status tone="good">{t('counterNotice.received')}</Status>
    {/if}
  </p>
  {#if data.notice}
    {@const notice = data.notice}
    <Panel title={t('counterNotice.notice')} id="notice">
      <p>
        <Badge
          tone={notice.state === 'rejected' || notice.state === 'restored'
            ? 'good'
            : 'warning'}
        >
          {t(noticeStates[notice.state])}
        </Badge>
      </p>
      <p>
        {t('counterNotice.stateExplain', {state: notice.state})}
      </p>
      <Facts facts={noticeFacts(notice)} />
    </Panel>
    {#if answerable.includes(notice.state)}
      <Panel title={t('counterNotice.form')}>
        <p class="small">{t('counterNotice.explain')}</p>
        <form
          method="post"
          action="?{new URLSearchParams({notice: notice.takedown_id})}&/answer"
          use:enhance
        >
          <Fields>
            <Sender
              statements={[
                {name: 'mistake', words: 'counterNotice.mistake'},
                {name: 'consent', words: 'counterNotice.consent'},
              ]}
            />
          </Fields>
          <button>{t('counterNotice.send')}</button>
        </form>
      </Panel>
    {/if}
  {:else}
    <Panel title={t('counterNotice.find')}>
      <form method="get">
        <label for="notice">{t('counterNotice.number')}</label>
        <div class="field">
          <input
            id="notice"
            name="notice"
            value={data.number ?? ''}
            autocomplete="off"
            spellcheck="false"
            aria-describedby="notice-help"
            required
          />
          <button>{t('counterNotice.open')}</button>
        </div>
        <p id="notice-help" class="small">{t('counterNotice.numberHelp')}</p>
      </form>
    </Panel>
  {/if}
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .field {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .field input {
    flex: 1 1 18rem;
    margin: 0;
  }
</style>
