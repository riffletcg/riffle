<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {size, t} from '#lib/words.ts';
  import SourceName from '../SourceName.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const title = $derived(t('dataset.title', {dataset: data.dataset}));
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('dataset.description', {dataset: data.dataset})}
/>

<svelte:head>
  {#if data.jsonLd}
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- the release's own description, written as JSON with every < escaped -->
    {@html data.jsonLd}
  {/if}
</svelte:head>

<PageHeader
  eyebrow={t('data.title')}
  {title}
  subtitle={data.description ?? t('dataset.what')}
/>

{#if data.served}
  <Panel title={t('dataset.licence.heading')} id="licence">
    {#if data.served.licence}
      <p>{data.served.licence.covers}</p>
      <p>
        <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an outside address, as the release's manifest names it -->
        <a href={data.served.licence.url}>
          {t('dataset.licence.read', {spdx: data.served.licence.spdx})}
        </a>
      </p>
    {:else}
      <p>{t('dataset.licence.none')}</p>
    {/if}
  </Panel>

  <Panel title={t('dataset.sources.heading')} id="sources" flush>
    <Scrolling labelledby="sources">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('data.sources.source')}</th>
            <th scope="col">{t('data.sources.notice')}</th>
            <th scope="col">{t('data.sources.usedUnder')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.served.sources as source (source.source)}
            <tr>
              <th scope="row"><SourceName {...source} /></th>
              <td>
                {source.text}
                {#each source.notices as notice (notice)}
                  <span class="notice">{notice}</span>
                {/each}
              </td>
              <td>{source.usedUnder}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>

  <Panel title={t('dataset.files.heading')} id="files">
    <p>{t('dataset.files.intro', {version: data.served.version})}</p>
    <ul class="files">
      {#each data.served.descriptors as path (path)}
        <li>
          <a
            href={resolve('/data/[dataset]/[version]/[...file]', {
              dataset: data.dataset,
              version: data.served.version,
              file: path,
            })}
          >
            {path}
          </a>
        </li>
      {/each}
    </ul>
  </Panel>
{/if}

<Panel title={t('dataset.versions.heading')} id="versions" flush>
  <Scrolling labelledby="versions">
    <table class="versions">
      <thead>
        <tr>
          <th scope="col">{t('data.releases.version')}</th>
          <th scope="col">{t('dataset.versions.channel')}</th>
          <th scope="col">{t('data.releases.published')}</th>
          <th scope="col" class="number">{t('data.releases.size')}</th>
          <th scope="col">{t('dataset.versions.state')}</th>
        </tr>
      </thead>
      <tbody>
        {#each data.versions as entry (entry.version + entry.channel)}
          <tr>
            <th scope="row" class="version">
              {#if entry.withdrawn}
                {entry.version}
              {:else}
                <a
                  href={resolve('/data/[dataset]/[version]/[...file]', {
                    dataset: data.dataset,
                    version: entry.version,
                    file: 'manifest.json',
                  })}
                >
                  {entry.version}
                </a>
              {/if}
            </th>
            <td>{entry.channel}</td>
            <td>{t('set.day', {day: entry.created})}</td>
            <td class="number">{size(entry.bytes)}</td>
            <td>
              {#if entry.withdrawn}
                <Badge tone="bad">
                  {t('dataset.versions.withdrawn', {day: entry.withdrawn})}
                </Badge>
                {#if entry.reason}
                  <span class="notice">{entry.reason}</span>
                {/if}
                {#if entry.successor}
                  <span class="notice">
                    {t('dataset.versions.successor', {
                      version: entry.successor,
                    })}
                  </span>
                {/if}
              {:else if entry.version === data.served?.version}
                <Badge tone="good">{t('dataset.versions.served')}</Badge>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</Panel>

<style>
  .version {
    font-family: var(--font-mono);
  }

  .versions td {
    white-space: nowrap;
  }

  .notice {
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .files {
    margin: 0;
    font-family: var(--font-mono);
  }
</style>
