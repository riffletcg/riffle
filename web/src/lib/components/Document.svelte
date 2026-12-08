<!-- A policy page set for long reading: a sheet of its own with a readable line, its lead, and headed sections a link can point to. -->
<script lang="ts" module>
  import type {MessageKey, Values} from '#lib/i18n.ts';

  /** One headed part of a document: paragraphs, then a list, each optional. */
  export interface Section {
    heading: MessageKey;
    paragraphs?: MessageKey[];
    items?: MessageKey[];
  }

  /**
   * The id of a section's heading, made from its message's key, so that a
   * link to it holds in every language: `privacy.who.heading` is `who`.
   */
  export const anchor = (heading: MessageKey) =>
    heading.split('.').slice(1, -1).join('-');
</script>

<script lang="ts">
  import type {Snippet} from 'svelte';
  import {t} from '#lib/words.ts';
  import Head from './Head.svelte';
  import Message from './Message.svelte';
  import PageHeader from './PageHeader.svelte';

  interface Props {
    title: MessageKey;
    description: MessageKey;
    /** The day the document last changed, as `YYYY-MM-DD`. */
    updated?: string;
    /** The paragraphs before the first heading. */
    lead?: MessageKey[];
    sections?: Section[];
    /** The values the document's messages take. */
    values?: Values;
    /** What the page shows between the lead and the first section. */
    children?: Snippet;
  }

  const {
    title,
    description,
    updated,
    lead = [],
    sections = [],
    values,
    children,
  }: Props = $props();
</script>

<Head
  title={t('layout.title', {page: t(title)})}
  description={t(description)}
/>

<article class="document">
  <PageHeader
    title={t(title)}
    subtitle={updated
      ? t('document.updated', {updated: new Date(updated)})
      : undefined}
  />
  {#each lead as paragraph (paragraph)}
    <p class="lead"><Message id={paragraph} {values} /></p>
  {/each}
  {@render children?.()}
  {#each sections as section (section.heading)}
    <h2 id={anchor(section.heading)}>{t(section.heading)}</h2>
    {#each section.paragraphs ?? [] as paragraph (paragraph)}
      <p><Message id={paragraph} {values} /></p>
    {/each}
    {#if section.items}
      <ul>
        {#each section.items as item (item)}
          <li><Message id={item} {values} /></li>
        {/each}
      </ul>
    {/if}
  {/each}
</article>

<style>
  .document {
    max-inline-size: calc(var(--measure) + 2 * var(--space-7));
    margin-inline: auto;
    padding: var(--space-6) var(--space-7) var(--space-5);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-large);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  /* The paragraphs before the first heading introduce the page, so they read a step larger. */
  .lead {
    font-size: var(--size-lead);
  }

  h2 {
    margin-block: var(--space-4) var(--space-1-5);
    padding-block-start: var(--space-4);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .document > :global(:last-child) {
    margin-block-end: 0;
  }

  /* On a phone the sheet would only narrow the line, so the text sits on the page. */
  @media (width < 48rem) {
    .document {
      padding: 0;
      border: 0;
      background: none;
      box-shadow: none;
    }
  }
</style>
