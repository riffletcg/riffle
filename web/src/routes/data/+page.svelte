<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {number, size, t} from '#lib/words.ts';
  import SourceName from './SourceName.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const newest = $derived(
    data.releases
      .map(release => release.created)
      .sort((a, b) => b.getTime() - a.getTime())[0],
  );

  const stats = $derived([
    {label: t('data.stats.datasets'), value: number(data.releases.length)},
    ...(data.releases.length
      ? [
          {
            label: t('data.stats.size'),
            value: size(
              data.releases.reduce((sum, each) => sum + each.bytes, 0),
            ),
          },
        ]
      : []),
    ...(newest
      ? [{label: t('data.stats.newest'), value: t('set.day', {day: newest})}]
      : []),
    {label: t('data.stats.sources'), value: number(data.sources.length)},
  ]);
</script>

<Head
  title={t('layout.title', {page: t('data.title')})}
  description={t('data.description')}
/>

<PageHeader title={t('data.title')} subtitle={t('data.what')} />

<Stats {stats} />

<Panel title={t('data.releases.heading')} id="releases" flush>
  {#if data.releases.length}
    <p class="intro">{t('data.releases.intro')}</p>
    <Scrolling labelledby="releases">
      <table class="releases">
        <thead>
          <tr>
            <th scope="col">{t('data.releases.dataset')}</th>
            <th scope="col">{t('data.releases.version')}</th>
            <th scope="col">{t('data.releases.published')}</th>
            <th scope="col" class="number">{t('data.releases.size')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.releases as release (release.dataset)}
            <tr>
              <th scope="row">
                <a href={resolve('/data/[dataset]', release)}>
                  {release.dataset}
                </a>
              </th>
              <td class="version">{release.version}</td>
              <td>{t('set.day', {day: release.created})}</td>
              <td class="number">{size(release.bytes)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <div class="empty">
      <EmptyState title={t('data.releases.empty')} icon="data">
        <p>{t('data.releases.none')}</p>
      </EmptyState>
    </div>
  {/if}
</Panel>

<Panel title={t('data.sources.heading')} id="sources" flush>
  <p class="intro"><Message id="data.sources.intro" /></p>
  {#if data.sources.length}
    <Scrolling labelledby="sources">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('data.sources.source')}</th>
            <th scope="col">{t('data.sources.notice')}</th>
            <th scope="col">{t('data.sources.usedUnder')}</th>
            <th scope="col">{t('data.sources.datasets')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.sources as source (source.source)}
            <tr>
              <th scope="row"><SourceName {...source} /></th>
              <td>{source.text}</td>
              <td>{source.usedUnder}</td>
              <td>
                <!-- The datasets read as a line of text, so each link sits in it as a word does. -->
                {#each source.datasets as dataset, at (dataset)}
                  {#if at},
                  {/if}<a href={resolve('/data/[dataset]', {dataset})}>
                    {dataset}
                  </a>
                {/each}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p class="intro">{t('data.sources.none')}</p>
  {/if}
</Panel>

<style>
  .intro {
    max-inline-size: none;
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
    border-block-end: 0.0625rem solid var(--color-line);
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .version {
    font-family: var(--font-mono);
  }

  /* A release's facts are short, and each stays on one line. */
  .releases td {
    white-space: nowrap;
  }

  .empty {
    padding: var(--space-2);
  }

  .empty > :global(:last-child) {
    margin: 0;
  }
</style>
