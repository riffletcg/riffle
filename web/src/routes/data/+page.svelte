<script lang="ts">
  import {resolve} from '$app/paths';
  import Document from '#lib/components/Document.svelte';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
</script>

<Document
  title="data.title"
  description="data.description"
  lead={['data.what']}
  sections={[
    {
      heading: 'data.sources.heading',
      paragraphs: ['data.sources.intro'],
      items: [
        'data.sources.scryfall',
        'data.sources.mtgjson',
        'data.sources.tcgcsv',
        'data.sources.cardmarket',
        'data.sources.goatbots',
      ],
    },
  ]}
>
  <h2>{t('data.releases.heading')}</h2>
  {#if data.releases.length}
    <p>{t('data.releases.intro')}</p>
    <ul>
      {#each data.releases as release (release.dataset)}
        <li>
          <a
            href={resolve('/data/[dataset]/[version]/[...file]', {
              ...release,
              file: 'manifest.json',
            })}
          >
            {t('data.releases.release', release)}
          </a>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t('data.releases.none')}</p>
  {/if}
</Document>
