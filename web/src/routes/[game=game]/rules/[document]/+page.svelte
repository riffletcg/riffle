<script lang="ts">
  import {resolve} from '$app/paths';
  import Callout from '#lib/components/Callout.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Find from '../Find.svelte';
  import {anchor, day, sectionParts} from '../rules.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
  const document = $derived(data.document);
</script>

<Head
  title={t('layout.title', {page: document.title})}
  description={t('rules.documentAbout', {
    title: document.title,
    version: document.version,
    game: name,
  })}
/>

<PageHeader
  eyebrow={t('rules.nav')}
  title={document.title}
  subtitle={t('rules.kindAndVersion', {
    kind: t('rules.kind', {kind: document.kind}),
    version: document.version,
  })}
>
  <p class="small">
    <a href={resolve('/[game=game]/rules', {game: params.game})}>
      {t('rules.all', {game: name})}
    </a>
  </p>
</PageHeader>

<Stats
  stats={[
    {
      label: t('rules.published'),
      value: t('rules.date', {date: day(document.published)}),
    },
    {
      label: t('rules.effective'),
      value: document.effective
        ? t('rules.date', {date: day(document.effective)})
        : t('value.unknown'),
    },
    {label: t('rules.sections'), value: data.sections.length},
  ]}
/>

{#if data.newest}
  <Callout tone="info">
    <p>
      {t('rules.newer')}
      <a
        href={resolve('/[game=game]/rules/[document]', {
          game: params.game,
          document: data.newest.id,
        })}
      >
        {t('rules.newest', {version: data.newest.version})}
      </a>
    </p>
  </Callout>
{/if}

<Callout tone={document.released ? 'brand' : 'neutral'}>
  <p>
    {document.released ? t('rules.textReleased') : t('rules.headingsOnly')}
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the publisher's own address, from the release -->
    <a href={document.url} rel="external noreferrer">{t('rules.publisher')}</a>
  </p>
</Callout>

<!-- Another version of the document is a new search. -->
{#key document.id}
  <Find
    served={data}
    entries={async () => data.sections}
    parts={sectionParts}
    label={t('rules.filter')}
    counted={count => t('rules.filtered', {count})}
  >
    {#snippet children(found)}
      <ol class="sections">
        {#each found?.entries ?? data.sections as section (section.section)}
          <li id={anchor(section.section)}>
            <h2>
              <span class="number">{section.section}</span>
              {#if document.released}
                {section.heading}
              {:else}
                <!-- Where the release holds the headings alone, each leads to the publisher's own copy, which holds the text. -->
                <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the publisher's own address, from the release -->
                <a href={document.url} rel="external noreferrer">
                  {section.heading}
                </a>
              {/if}
            </h2>
            {#if section.text && section.spoken}
              <p>
                <span aria-hidden="true">{section.text}</span>
                <span class="visually-hidden">{section.spoken}</span>
              </p>
            {:else if section.text}
              <p>{section.text}</p>
            {/if}
          </li>
        {/each}
      </ol>
    {/snippet}
  </Find>
{/key}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .sections {
    margin-block: var(--space-3);
    padding: 0;
    list-style: none;
  }

  .sections li {
    margin-block-end: var(--space-2);
    scroll-margin-block-start: var(--space-4);
  }

  h2 {
    margin-block-end: var(--space-0-5);
    font-size: var(--size-text);
  }

  .number {
    margin-inline-end: var(--space-1);
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  li:target {
    border-radius: var(--radius-small);
    background: var(--color-tint);
  }
</style>
