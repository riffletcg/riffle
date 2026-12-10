<script lang="ts">
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const serviceTone: Record<typeof data.service, Tone> = {
    working: 'good',
    unready: 'warning',
    unreachable: 'bad',
  };
</script>

<Head
  title={t('layout.title', {page: t('status.title')})}
  description={t('status.description')}
/>

<PageHeader
  title={t('status.title')}
  subtitle={t('status.checked', {at: data.checked})}
/>

<Panel title={t('status.site.heading')}>
  <p><Badge tone="good">{t('status.site.state')}</Badge></p>
  <p>{t('status.site.explain')}</p>
</Panel>

<Panel title={t('status.service.heading')}>
  <p>
    <Badge tone={serviceTone[data.service]}>
      {t('status.service.state', {state: data.service})}
    </Badge>
  </p>
  <p>{t('status.service.explain', {state: data.service})}</p>
</Panel>

<Panel title={t('status.data.heading')} id="data" flush>
  {#if data.data}
    <p class="intro">
      <Badge tone={data.data.stale ? 'warning' : 'good'}>
        {t('status.data.state', {stale: String(data.data.stale)})}
      </Badge>
      {t('status.data.explain', {
        stale: String(data.data.stale),
        expires: data.data.expires,
      })}
    </p>
    <Scrolling labelledby="data">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('data.releases.dataset')}</th>
            <th scope="col">{t('data.releases.published')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.data.releases as release (release.dataset)}
            <tr>
              <th scope="row">{release.dataset}</th>
              <td>{t('set.day', {day: release.created})}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p class="intro">
      <Badge tone="bad">{t('status.data.unread')}</Badge>
    </p>
  {/if}
</Panel>

<style>
  .intro {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    border-block-end: 0.0625rem solid var(--color-line);
  }
</style>
