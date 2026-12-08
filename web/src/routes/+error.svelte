<script lang="ts">
  import {page} from '$app/state';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import {t} from '#lib/words.ts';

  const values = $derived({status: page.status});
</script>

<Head
  title={t('layout.title', {page: t('error.title', values)})}
  description={t('error.body', values)}
/>

<div class="error">
  <EmptyState
    title={t('error.title', values)}
    level={1}
    icon={page.status === 404 ? 'search' : 'alert'}
  >
    <p class="status">{t('error.status', values)}</p>
    <p>{t('error.body', values)}</p>
    {#snippet actions()}
      <Message id="error.home" linkClass="button" />
    {/snippet}
  </EmptyState>
</div>

<style>
  .error {
    max-inline-size: 36rem;
    margin: var(--space-6) auto;
  }

  .status {
    margin-block-end: var(--space-1);
    color: var(--color-link);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }
</style>
