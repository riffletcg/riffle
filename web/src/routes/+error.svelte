<script lang="ts">
  import {page} from '$app/state';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import {t} from '#lib/words.ts';

  const values = $derived({status: page.status});
</script>

<Head
  title={t('layout.title', {page: t('error.title', values)})}
  description={t('error.body', values)}
/>

<h1>{t('error.title', values)}</h1>
<p class="status">{t('error.status', values)}</p>
<p>{t('error.body', values)}</p>
<p><Message id="error.home" /></p>

<style>
  .status {
    color: var(--color-text-muted);
    font: var(--size-small) / var(--leading-text) var(--font-small);
  }
</style>
