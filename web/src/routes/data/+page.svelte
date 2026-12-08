<script lang="ts">
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import Badge from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  interface Source {
    /** The source's name, linked to its site. */
    name: MessageKey;
    gives: MessageKey;
    /** How often the source publishes, which is how often Riffle fetches it. */
    cadence: MessageKey;
  }

  const sources: Source[] = [
    {
      name: 'data.sources.scryfall.name',
      gives: 'data.sources.scryfall.gives',
      cadence: 'data.sources.daily',
    },
    {
      name: 'data.sources.mtgjson.name',
      gives: 'data.sources.mtgjson.gives',
      cadence: 'data.sources.daily',
    },
    {
      name: 'data.sources.tcgcsv.name',
      gives: 'data.sources.tcgcsv.gives',
      cadence: 'data.sources.daily',
    },
    {
      name: 'data.sources.cardmarket.name',
      gives: 'data.sources.cardmarket.gives',
      cadence: 'data.sources.daily',
    },
    {
      name: 'data.sources.goatbots.name',
      gives: 'data.sources.goatbots.gives',
      cadence: 'data.sources.daily',
    },
  ];

  const newest = $derived(
    data.releases
      .map(release => release.created)
      .sort((a, b) => b.getTime() - a.getTime())[0],
  );

  const stats = $derived([
    {label: t('data.stats.datasets'), value: data.releases.length},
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
    {label: t('data.stats.sources'), value: sources.length},
  ]);

  // A size is written in the largest unit it fills, as a reader would say it.
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte'] as const;
  function size(bytes: number): string {
    const step = Math.min(
      units.length - 1,
      Math.max(0, Math.floor(Math.log10(bytes) / 3)),
    );
    return new Intl.NumberFormat(page.data.messages.locale, {
      style: 'unit',
      unit: units[step],
      unitDisplay: 'narrow',
      maximumFractionDigits: step ? 1 : 0,
    }).format(bytes / 1000 ** step);
  }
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
                <a
                  href={resolve('/data/[dataset]/[version]/[...file]', {
                    ...release,
                    file: 'manifest.json',
                  })}
                >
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
  <Scrolling labelledby="sources">
    <table>
      <thead>
        <tr>
          <th scope="col">{t('data.sources.source')}</th>
          <th scope="col">{t('data.sources.gives')}</th>
          <th scope="col">{t('data.sources.cadence')}</th>
        </tr>
      </thead>
      <tbody>
        {#each sources as source (source.name)}
          <tr>
            <th scope="row"><Message id={source.name} /></th>
            <td>{t(source.gives)}</td>
            <td><Badge tone="info">{t(source.cadence)}</Badge></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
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
