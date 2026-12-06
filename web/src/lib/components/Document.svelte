<script lang="ts" module>
  import type {MessageKey, Values} from '#lib/i18n.ts';

  /** One headed part of a document: paragraphs, then a list, each optional. */
  export interface Section {
    heading: MessageKey;
    paragraphs?: MessageKey[];
    items?: MessageKey[];
  }
</script>

<script lang="ts">
  import type {Snippet} from 'svelte';
  import {t} from '#lib/words.ts';
  import Head from './Head.svelte';
  import Message from './Message.svelte';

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

<h1>{t(title)}</h1>
{#if updated}
  <p class="updated">
    {t('document.updated', {updated: new Date(updated)})}
  </p>
{/if}
{#each lead as paragraph (paragraph)}
  <p><Message id={paragraph} {values} /></p>
{/each}
{@render children?.()}
{#each sections as section (section.heading)}
  <h2>{t(section.heading)}</h2>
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

<style>
  .updated {
    color: var(--color-text-muted);
    font: var(--size-small) / var(--leading-text) var(--font-small);
  }
</style>
