<script lang="ts">
  import {anchor} from '#lib/components/Document.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {site} from '#lib/site.ts';
  import {t} from '#lib/words.ts';
  import Versions from './Versions.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('changelog.title')})}
  description={t('changelog.description')}
/>

<PageHeader title={t('changelog.title')} subtitle={t('changelog.intro')} />

<Panel
  title={t('changelog.policy.heading')}
  id={anchor('changelog.policy.heading')}
>
  <p>{t('changelog.policy.additive')}</p>
  <p>{t('changelog.policy.notice', {months: site.apiNotice})}</p>
  <p>{t('changelog.policy.sunset')}</p>
</Panel>

<h2 class="part">{t('changelog.site.heading')}</h2>
<Versions versions={data.site} />

<h2 class="part">{t('changelog.api.heading')}</h2>
<Versions versions={data.api} />

<style>
  .part {
    margin-block: var(--space-5) var(--space-2);
  }
</style>
