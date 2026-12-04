<script lang="ts">
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {t} from '#lib/words.ts';

  const rules: MessageKey[] = [
    'home.rules.free',
    'home.rules.reading',
    'home.rules.tracking',
    'home.rules.open',
  ];
</script>

<Head title={t('site.name')} description={t('site.tagline')} />

<h1>{t('site.tagline')}</h1>
<p>{t('home.what')}</p>
<p><Message id="home.state" /></p>

<h2>{t('home.rules.heading')}</h2>
<ul>
  {#each rules as rule (rule)}
    <li>{t(rule)}</li>
  {/each}
</ul>
<p><Message id="home.rules.more" /></p>
