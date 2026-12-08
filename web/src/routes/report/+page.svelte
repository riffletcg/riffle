<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {t} from '#lib/words.ts';
  import {copyrightHref, kinds, reasons, reportHref} from './moderated.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // An action keeps the query, so the page still knows what is reported once it is sent.
  const action = (name: string) =>
    data.target && `${reportHref(data.target, data.author)}&/${name}`;
</script>

<Head
  title={t('layout.title', {page: t('report.title')})}
  description={t('report.description')}
  indexed={false}
/>

<PageHeader title={t('report.title')} subtitle={t('report.description')}>
  {#snippet actions()}
    <a class="button quiet" href={resolve('/report/policy')}>
      {t('policy.title')}
    </a>
  {/snippet}
</PageHeader>

{#if !data.target}
  <EmptyState title={t('report.nothing')} icon="alert" level={2}>
    <p>{t('report.nothingExplain')}</p>
  </EmptyState>
{:else if !data.me}
  <SignedOut
    icon="alert"
    title={t('report.signedOut')}
    note={t('report.signedOutNote')}
  />
  <p class="copyright">
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where the address is made -->
    <a href={copyrightHref(data.target)}>{t('report.copyright')}</a>
  </p>
{:else}
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.reported}
      <Status tone="good">{t('report.reported')}</Status>
    {:else if form?.blocked}
      <Status tone="good">{t('report.blocked')}</Status>
    {/if}
  </p>

  <div class="columns">
    <Panel title={t('report.form')}>
      {#if form?.reported}
        <p>{t('report.reportedExplain')}</p>
      {:else}
        <form method="post" action={action('report')} use:enhance>
          <input type="hidden" name="kind" value={data.target.kind} />
          <input type="hidden" name="id" value={data.target.id} />
          <fieldset>
            <legend>
              {t('report.what', {thing: t(kinds[data.target.kind])})}
            </legend>
            {#each Object.entries(reasons) as [reason, words], at (reason)}
              <label>
                <input
                  type="radio"
                  name="reason"
                  value={reason}
                  required
                  checked={!at}
                />
                {t(words)}
              </label>
            {/each}
          </fieldset>
          <p class="small">{t('report.explain')}</p>
          <button>{t('report.send')}</button>
        </form>
      {/if}
    </Panel>

    <div>
      {#if data.author}
        <Panel title={t('report.block')}>
          <p class="small">{t('report.blockExplain')}</p>
          {#if form?.blocked}
            <a href={resolve('/report/blocks')}>{t('blocks.title')}</a>
          {:else}
            <form method="post" action={action('block')} use:enhance>
              <input type="hidden" name="author" value={data.author} />
              <button class="quiet">{t('report.blockIt')}</button>
            </form>
          {/if}
        </Panel>
      {/if}
      <Panel title={t('report.copyrightTitle')}>
        <p class="small">{t('report.copyrightExplain')}</p>
        <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved where the address is made -->
        <a href={copyrightHref(data.target)}>{t('report.copyright')}</a>
      </Panel>
    </div>
  </div>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 22rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  @media (width < 60rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  fieldset {
    display: grid;
    gap: var(--space-1);
    margin-block-end: var(--space-2);
  }

  .copyright {
    text-align: center;
  }
</style>
