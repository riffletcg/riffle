<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {t} from '#lib/words.ts';
  import {copyrightHref, kinds} from '../moderated.ts';
  import Sender from '../Sender.svelte';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('copyright.title')})}
  description={t('copyright.description')}
  indexed={false}
/>

<PageHeader title={t('copyright.title')} subtitle={t('copyright.description')}>
  {#snippet actions()}
    <a class="button quiet" href={resolve('/report/policy')}>
      {t('policy.title')}
    </a>
  {/snippet}
</PageHeader>

<p role="status" class="told">
  {#if form?.received}
    <Status tone="good">
      {t('copyright.received', {number: form.received})}
    </Status>
  {/if}
</p>

{#if form?.received}
  <p>{t('copyright.next')}</p>
{:else if !data.target}
  <EmptyState title={t('report.nothing')} icon="alert" level={2}>
    <p>{t('copyright.nothingExplain')}</p>
  </EmptyState>
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <Panel title={t('copyright.form')}>
    <p>{t('copyright.about', {thing: t(kinds[data.target.kind])})}</p>
    <p class="small">{t('copyright.explain')}</p>
    <!-- The action keeps the query, so a refused notice still names its target. -->
    <form
      method="post"
      action="{copyrightHref(data.target)}&/notice"
      use:enhance
    >
      <input type="hidden" name="kind" value={data.target.kind} />
      <input type="hidden" name="id" value={data.target.id} />
      <Fields>
        <div class="wide">
          <label for="work">{t('copyright.work')}</label>
          <textarea
            id="work"
            name="work"
            maxlength="2000"
            aria-describedby="work-help"
            required></textarea>
        </div>
        <p id="work-help" class="small wide">{t('copyright.workHelp')}</p>
        <Sender
          statements={[
            {name: 'good_faith', words: 'copyright.goodFaith'},
            {name: 'accurate', words: 'copyright.accurate'},
          ]}
          emailHelp="copyright.emailHelp"
        />
      </Fields>
      <button>{t('copyright.send')}</button>
    </form>
  </Panel>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }
</style>
