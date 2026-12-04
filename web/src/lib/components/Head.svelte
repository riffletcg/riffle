<script lang="ts">
  import {page} from '$app/state';
  import {site} from '#lib/site.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    title: string;
    description: string;
  }

  const {title, description}: Props = $props();

  // A link preview is fetched by another site, so these are full addresses.
  const address = $derived(site.origin + page.url.pathname);
</script>

<svelte:head>
  <title>{title}</title>
  <meta name="description" content={description} />
  <link rel="canonical" href={address} />
  <meta property="og:type" content="website" />
  <meta property="og:url" content={address} />
  <meta property="og:title" content={title} />
  <meta property="og:description" content={description} />
  <meta property="og:image" content={site.origin + '/link-preview.png'} />
  <meta property="og:image:type" content="image/png" />
  <meta property="og:image:width" content="2400" />
  <meta property="og:image:height" content="1260" />
  <meta property="og:image:alt" content={t('site.preview')} />
  <meta name="twitter:card" content="summary_large_image" />
</svelte:head>
