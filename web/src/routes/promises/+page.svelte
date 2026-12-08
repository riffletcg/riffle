<script lang="ts">
  import {anchor, type Section} from '#lib/components/Document.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import {t} from '#lib/words.ts';

  // The first four are the ones the home page lists, in its order.
  const promises: Section[] = [
    {heading: 'promises.free.heading', paragraphs: ['promises.free.body']},
    {
      heading: 'promises.reading.heading',
      paragraphs: ['promises.reading.body'],
    },
    {
      heading: 'promises.tracking.heading',
      paragraphs: ['promises.tracking.body'],
    },
    {heading: 'promises.open.heading', paragraphs: ['promises.open.body']},
    {heading: 'promises.rights.heading', paragraphs: ['promises.rights.body']},
    {heading: 'promises.costs.heading', paragraphs: ['promises.costs.body']},
    {heading: 'promises.end.heading', paragraphs: ['promises.end.body']},
    {
      heading: 'promises.requests.heading',
      paragraphs: ['promises.requests.body', 'promises.requests.today'],
    },
  ];
</script>

<Head
  title={t('layout.title', {page: t('promises.title')})}
  description={t('promises.description')}
/>

<PageHeader title={t('promises.title')} subtitle={t('promises.intro')} />

<ul class="promises">
  {#each promises as promise (promise.heading)}
    <li>
      <span class="mark"><Icon name="check" /></span>
      <h2 id={anchor(promise.heading)}>{t(promise.heading)}</h2>
      {#each promise.paragraphs ?? [] as paragraph (paragraph)}
        <p><Message id={paragraph} /></p>
      {/each}
    </li>
  {/each}
</ul>

<style>
  .promises {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 30rem), 1fr));
    gap: var(--space-2);
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: var(--space-2);
    align-content: start;
    margin: 0;
    padding: var(--space-3);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
  }

  .mark {
    display: grid;
    place-items: center;
    inline-size: 2.25rem;
    block-size: 2.25rem;
    border-radius: var(--radius-small);
    background: var(--color-deep);
    color: var(--color-orange);
  }

  .mark :global(.icon) {
    stroke-width: 2.5;
  }

  h2 {
    align-self: center;
    margin: 0 0 var(--space-1);
    font-size: var(--size-lead);
  }

  p {
    grid-column: 2;
    color: var(--color-text-muted);
  }

  p:last-child {
    margin-block-end: 0;
  }
</style>
