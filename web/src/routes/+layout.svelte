<script lang="ts">
  import '#lib/styles/site.css';
  import {asset, resolve} from '$app/paths';
  import {page} from '$app/state';
  import Message from '#lib/components/Message.svelte';
  import {about, areas, type NavigationLink} from '#lib/navigation.ts';
  import {site} from '#lib/site.ts';
  import {t} from '#lib/words.ts';
  import type {LayoutProps} from './$types';

  const {children}: LayoutProps = $props();
</script>

{#snippet list(links: NavigationLink[])}
  <ul>
    {#each links as link (link.path)}
      <li>
        <a
          href={resolve(link.path)}
          aria-current={page.url.pathname === link.path ? 'page' : undefined}
        >
          {t(link.label)}
        </a>
      </li>
    {/each}
  </ul>
{/snippet}

{#if !page.data.bare}
  <a class="skip" href="#content">{t('layout.skip')}</a>

  <header>
    <a class="wordmark" href={resolve('/')}>
      <img
        src={asset('wordmark.svg')}
        alt={t('site.name')}
        width="392"
        height="87"
      />
    </a>
    <nav aria-label={t('layout.areas')}>{@render list(areas)}</nav>
  </header>
{/if}

<main id="content" tabindex="-1">
  {@render children()}
</main>

<footer>
  {#if !page.data.bare}
    <nav aria-label={t('layout.about')}>{@render list(about)}</nav>
  {/if}
  <p>{t('layout.independent')}</p>
  <p>{t('notice.wizards')}</p>
  {#if !page.data.bare}
    <p><Message id="layout.version" values={{version: site.version}} /></p>
  {/if}
</footer>

<style>
  header,
  main,
  footer {
    max-inline-size: var(--measure);
    margin-inline: auto;
    padding-inline: var(--space-3);
  }

  header {
    padding-block: var(--space-7) var(--space-5);
    text-align: center;
  }

  .wordmark {
    display: inline-block;
  }

  .wordmark img {
    display: block;
    block-size: 4rem;
    inline-size: auto;
    max-inline-size: 100%;
  }

  nav ul {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Each link is tall enough to be an easy target for a finger. */
  nav a {
    display: inline-block;
    padding-block: var(--space-1);
  }

  nav a[aria-current='page'] {
    color: var(--color-text);
    font-weight: bold;
  }

  header nav ul {
    justify-content: center;
    margin-block-start: var(--space-3);
  }

  footer {
    margin-block-start: var(--space-7);
    padding-block: var(--space-2) var(--space-5);
    border-block-start: 0.0625rem solid var(--color-line);
    color: var(--color-text-muted);
    font: var(--size-small) / var(--leading-text) var(--font-small);
  }

  footer nav {
    margin-block-end: var(--space-2);
  }

  footer p {
    margin-block: 0 var(--space-1);
  }

  .skip {
    position: absolute;
    inset-block-start: var(--space-1);
    inset-inline-start: var(--space-1);
    padding: var(--space-1) var(--space-2);
    background: var(--color-surface);
  }

  /* The skip link stays off the screen until the keyboard reaches it. */
  .skip:not(:focus) {
    clip-path: inset(50%);
    block-size: 1px;
    inline-size: 1px;
    overflow: hidden;
    white-space: nowrap;
  }
</style>
