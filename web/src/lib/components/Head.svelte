<script lang="ts">
  import {page} from '$app/state';
  import {isUnlisted} from '#lib/headers.ts';
  import {site} from '#lib/site.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    title: string;
    description: string;
    /**
     * Whether search engines may list the page. A page that is not listed,
     * such as one of a reader's own, also has no canonical address and no
     * link preview. The addresses `isUnlisted` names are never
     * listed, whatever this says.
     */
    indexed?: boolean;
  }

  const {title, description, indexed = true}: Props = $props();
  const listed = $derived(indexed && !isUnlisted(page.url.pathname));

  // A link preview is fetched by another site, so these are full addresses.
  // The query is left out, so a search engine lists one page for all of them.
  const address = $derived(site.origin + page.url.pathname);
</script>

<svelte:head>
  <title>{title}</title>
  <meta name="description" content={description} />
  {#if listed}
    <link rel="canonical" href={address} />
    <meta property="og:type" content="website" />
    <meta property="og:site_name" content={t('site.name')} />
    <meta
      property="og:locale"
      content={page.data.messages.locale.replace('-', '_')}
    />
    <meta property="og:url" content={address} />
    <meta property="og:title" content={title} />
    <meta property="og:description" content={description} />
    <meta property="og:image" content={site.origin + '/link-preview.png'} />
    <meta property="og:image:type" content="image/png" />
    <meta property="og:image:width" content="2400" />
    <meta property="og:image:height" content="1260" />
    <meta property="og:image:alt" content={t('site.preview')} />
    <meta name="twitter:card" content="summary_large_image" />
  {:else}
    <meta name="robots" content="noindex" />
  {/if}
</svelte:head>
