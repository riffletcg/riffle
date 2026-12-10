<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import Callout from '#lib/components/Callout.svelte';
  import Facts from '#lib/components/Facts.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {person} from '#lib/people.ts';
  import {t} from '#lib/words.ts';
  import Passkey from '../../Passkey.svelte';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('staff.closing.title')})}
  description={t('staff.closing.description')}
  indexed={false}
/>

<PageHeader
  eyebrow={t('staff.title')}
  title={t('staff.closing.title')}
  subtitle={t('staff.closing.description')}
>
  {#snippet actions()}
    <a class="button quiet" href={resolve('/staff')}>{t('staff.back')}</a>
  {/snippet}
</PageHeader>

{#if 'passkey' in data}
  <Passkey />
{:else}
  {@const account = data.account}
  <Callout tone="info" icon="promises" compact>
    <p>{t('staff.logged')}</p>
  </Callout>
  <Panel title={person(account.user_id, '', data.names)} id="account">
    <Facts
      facts={[
        {term: t('staff.closing.id'), value: account.user_id, code: true},
        {
          term: t('staff.closing.made'),
          value: t('notice.at', {at: new Date(account.created_at)}),
        },
        {
          term: t('staff.closing.trust'),
          value: String(account.trust_level),
        },
        ...(account.deleted_at
          ? [
              {
                term: t('staff.closing.erased'),
                value: t('notice.at', {at: new Date(account.deleted_at)}),
              },
            ]
          : []),
      ]}
    />
  </Panel>
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.closed}
      <Status tone="good">
        {t('staff.closing.done', {until: new Date(form.closed)})}
      </Status>
    {/if}
  </p>
  {#if !account.deleted_at && !form?.closed}
    <Panel title={t('staff.closing.form')}>
      <Callout tone="bad" icon="warning" compact>
        <p>{t('staff.closing.warning')}</p>
      </Callout>
      <form method="post" action="?/close" use:enhance>
        <label for="reason">{t('staff.closing.reason')}</label>
        <textarea
          id="reason"
          name="reason"
          maxlength="2000"
          aria-describedby="reason-help"
          required></textarea>
        <p id="reason-help" class="small">{t('staff.closing.reasonHelp')}</p>
        <button class="danger">{t('staff.closing.close')}</button>
      </form>
    </Panel>
  {/if}
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  textarea {
    min-block-size: 6rem;
  }
</style>
