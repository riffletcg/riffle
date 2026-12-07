<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {areas} from '#lib/navigation.ts';
  import {t} from '#lib/words.ts';

  const rules: MessageKey[] = [
    'home.rules.free',
    'home.rules.reading',
    'home.rules.tracking',
    'home.rules.open',
  ];
</script>

<Head title={t('site.name')} description={t('site.tagline')} />

<section class="opening">
  <h1>{t('site.tagline')}</h1>
  <p>{t('home.what')}</p>
</section>

<ul class="areas">
  {#each areas as area (area.path)}
    <li>
      <a href={resolve(area.path)}>
        <strong>{t(area.label)}</strong>
        <span>{t(area.description)}</span>
      </a>
    </li>
  {/each}
</ul>

<section class="rules">
  <h2>{t('home.rules.heading')}</h2>
  <ul>
    {#each rules as rule (rule)}
      <li>{t(rule)}</li>
    {/each}
  </ul>
  <p><Message id="home.rules.more" /></p>
</section>

<p class="state"><Message id="home.state" /></p>

<style>
  .opening {
    margin-block-end: var(--space-5);
    text-align: center;
  }

  .opening h1 {
    max-inline-size: 46rem;
    margin-inline: auto;
    font-size: clamp(1.75rem, 1.2rem + 2vw, 2.5rem);
  }

  .opening p {
    margin-inline: auto;
    color: var(--color-text-muted);
    font-size: var(--size-lead);
  }

  .areas {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: var(--space-2);
    max-inline-size: none;
    margin-block-end: var(--space-5);
    padding: 0;
    list-style: none;
  }

  .areas li {
    margin: 0;
  }

  .areas a {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    block-size: 100%;
    padding: var(--space-2) var(--space-3);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow);
    color: var(--color-text);
    text-decoration: none;
  }

  .areas a:hover {
    border-color: var(--color-brand);
  }

  .areas strong {
    color: var(--color-link);
    font-size: 1.0625rem;
  }

  .areas span {
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .rules {
    max-inline-size: var(--measure);
    margin-inline: auto;
    padding: var(--space-3);
    border-radius: var(--radius);
    background: var(--color-tint);
  }

  .rules h2 {
    margin-block-start: 0;
  }

  .rules ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
    gap: var(--space-1) var(--space-3);
    padding: 0;
    list-style: none;
  }

  .rules li {
    position: relative;
    margin: 0;
    padding-inline-start: 1.5rem;
  }

  .rules li::before {
    content: '✓';
    position: absolute;
    inset-inline-start: 0;
    color: var(--color-link);
    font-weight: 700;
  }

  .rules p {
    margin: 0;
  }

  .state {
    margin: var(--space-4) auto 0;
    color: var(--color-text-muted);
    text-align: center;
  }
</style>
