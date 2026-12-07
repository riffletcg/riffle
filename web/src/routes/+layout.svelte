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

  <header class:home={page.url.pathname === '/'}>
    <div class="frame">
      <a class="wordmark" href={resolve('/')}>
        <img
          src={asset('wordmark.svg')}
          alt={t('site.name')}
          width="392"
          height="87"
        />
      </a>
      <nav aria-label={t('layout.areas')}>{@render list(areas)}</nav>
    </div>
  </header>
{/if}

<main id="content" tabindex="-1" class="frame">
  {@render children()}
</main>

<footer>
  <div class="frame">
    {#if !page.data.bare}
      <nav aria-label={t('layout.about')}>{@render list(about)}</nav>
    {/if}
    <p>{t('layout.independent')}</p>
    <p>{t('notice.wizards')}</p>
    {#if !page.data.bare}
      <p><Message id="layout.version" values={{version: site.version}} /></p>
    {/if}
  </div>
</footer>

<style>
  .frame {
    max-inline-size: var(--frame);
    margin-inline: auto;
    padding-inline: var(--space-3);
  }

  header {
    position: sticky;
    inset-block-start: 0;
    z-index: 1;
    border-block-end: 0.0625rem solid var(--color-line);
    background: rgb(255 255 255 / 0.92);
    backdrop-filter: blur(0.5rem);
  }

  header .frame {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-3);
    padding-block: var(--space-1);
  }

  .wordmark {
    display: inline-block;
    padding-block: 0.375rem;
  }

  .wordmark img {
    display: block;
    block-size: 1.75rem;
    inline-size: auto;
    max-inline-size: 100%;
  }

  /* The home page opens with the logo and name, centred and large. */
  header.home {
    position: static;
    border: 0;
    background: none;
    backdrop-filter: none;
  }

  header.home .frame {
    flex-direction: column;
    padding-block: var(--space-7) var(--space-2);
  }

  header.home .wordmark img {
    block-size: 4.5rem;
  }

  nav ul {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  nav li + li {
    margin: 0;
  }

  /* Each link is tall enough to be an easy target for a finger. */
  header nav a {
    display: inline-block;
    padding: var(--space-1) 0.875rem;
    border-radius: 999rem;
    color: var(--color-text);
    font-size: 0.9375rem;
    font-weight: 500;
    text-decoration: none;
  }

  header nav a:hover {
    background: var(--color-tint);
    color: var(--color-link-hover);
  }

  header nav a[aria-current='page'] {
    background: var(--color-tint);
    color: var(--color-link-hover);
    font-weight: 650;
  }

  header.home nav ul {
    justify-content: center;
  }

  /* On a phone the header scrolls away, and its links are one row to swipe along. */
  @media (width < 48rem) {
    header {
      position: static;
    }

    header:not(.home) nav {
      inline-size: 100%;
      margin-inline: calc(-1 * var(--space-3));
      padding-inline: var(--space-2);
      overflow-x: auto;
      scrollbar-width: none;
    }

    header:not(.home) nav ul {
      flex-wrap: nowrap;
      inline-size: max-content;
    }

    header:not(.home) .frame {
      padding-block-end: 0.25rem;
    }
  }

  main {
    min-block-size: 60vh;
    padding-block: var(--space-5) var(--space-7);
  }

  footer {
    border-block-start: 0.0625rem solid var(--color-line);
    background: var(--color-surface);
    color: var(--color-text-muted);
    font: var(--size-small) / var(--leading-text) var(--font-text);
  }

  footer .frame {
    padding-block: var(--space-4) var(--space-5);
  }

  footer nav {
    margin-block-end: var(--space-2);
  }

  footer nav ul {
    gap: var(--space-1) var(--space-3);
  }

  footer nav a {
    display: inline-block;
    padding-block: var(--space-1);
    color: var(--color-text-muted);
  }

  footer nav a[aria-current='page'] {
    color: var(--color-text);
    font-weight: 650;
  }

  footer p {
    margin-block: 0 var(--space-1);
  }

  .skip {
    position: absolute;
    z-index: 2;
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
